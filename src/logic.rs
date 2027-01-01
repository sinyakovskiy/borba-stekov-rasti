//! «Дела» — чистая продуктовая логика без AppKit.
//! Модель, проекты, фильтры, группировка, сериализация и атомарное хранилище.
//! Этот модуль не зависит от интерфейса и полностью покрыт юнит-тестами.

use serde::{Deserialize, Serialize};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

pub const BUNDLE_ID: &str = "local.borba.c";
pub const APP_SUPPORT_DIR: &str = "local.borba.c";
pub const DATA_FILE: &str = "tasks.json";
pub const SCHEMA_VERSION: u32 = 1;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Project {
    pub id: String,
    pub name: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Task {
    pub id: String,
    pub title: String,
    pub done: bool,
    #[serde(default)]
    pub project_id: Option<String>,
    #[serde(default)]
    pub created_at: u64,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Filter {
    All,
    Active,
    Done,
}

impl Filter {
    /// Сегменты 0/1/2 в интерфейсе и пункты ⌘1/⌘2/⌘3.
    pub fn from_segment(i: isize) -> Filter {
        match i {
            1 => Filter::Active,
            2 => Filter::Done,
            _ => Filter::All,
        }
    }

    pub fn segment(self) -> isize {
        match self {
            Filter::All => 0,
            Filter::Active => 1,
            Filter::Done => 2,
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Filter::All => "Все",
            Filter::Active => "Активные",
            Filter::Done => "Выполненные",
        }
    }

    pub fn matches(self, task: &Task) -> bool {
        match self {
            Filter::All => true,
            Filter::Active => !task.done,
            Filter::Done => task.done,
        }
    }
}

fn default_version() -> u32 {
    SCHEMA_VERSION
}

fn default_true() -> bool {
    true
}

fn now_millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn next_id(prefix: &str) -> String {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    format!("{}-{}-{}", prefix, now_millis(), n)
}

/// Содержимое `tasks.json`. Проекты и задачи лежат рядом, звук — здесь же.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Data {
    #[serde(default = "default_version")]
    pub version: u32,
    #[serde(default = "default_true")]
    pub sound_enabled: bool,
    #[serde(default)]
    pub projects: Vec<Project>,
    #[serde(default)]
    pub tasks: Vec<Task>,
}

impl Default for Data {
    fn default() -> Self {
        Data {
            version: SCHEMA_VERSION,
            sound_enabled: true,
            projects: Vec::new(),
            tasks: Vec::new(),
        }
    }
}

/// Одна видимая группа основного списка: проект (или «Без проекта») и его задачи.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group {
    pub project_id: Option<String>,
    pub title: String,
    /// 0 — «Без проекта» (серый), 1.. — цвет проекта по порядку создания.
    pub color: usize,
    /// Задачи в порядке показа: новые сверху.
    pub tasks: Vec<Task>,
}

pub enum ProjectAdd {
    Created(Project),
    Duplicate,
    Empty,
    TooLong,
}

impl Data {
    /// Приводит загруженные данные в согласованное состояние.
    pub fn sanitize(&mut self) {
        self.version = SCHEMA_VERSION;
        let ids: Vec<String> = self.projects.iter().map(|p| p.id.clone()).collect();
        for task in &mut self.tasks {
            if let Some(pid) = &task.project_id {
                if !ids.contains(pid) {
                    task.project_id = None;
                }
            }
            // заголовок всегда одна строка без хвостовых пробелов
            task.title = task
                .title
                .replace(['\n', '\r', '\t'], " ")
                .trim()
                .to_string();
        }
        self.tasks.retain(|t| !t.title.is_empty());
    }

    // ---------- Задачи ----------

    /// Добавляет задачу в конец хранилища (в списке она окажется сверху).
    /// Пустые и пробельные строки игнорируются, края обрезаются.
    pub fn add_task(&mut self, raw_title: &str) -> Option<String> {
        let title = raw_title
            .replace(['\n', '\r', '\t'], " ")
            .trim()
            .to_string();
        if title.is_empty() {
            return None;
        }
        let id = next_id("t");
        self.tasks.push(Task {
            id: id.clone(),
            title,
            done: false,
            project_id: None,
            created_at: now_millis(),
        });
        Some(id)
    }

    pub fn task(&self, id: &str) -> Option<&Task> {
        self.tasks.iter().find(|t| t.id == id)
    }

    /// Переключает выполнение. Возвращает новое состояние `done`.
    pub fn toggle_task(&mut self, id: &str) -> Option<bool> {
        let task = self.tasks.iter_mut().find(|t| t.id == id)?;
        task.done = !task.done;
        Some(task.done)
    }

    pub fn delete_task(&mut self, id: &str) -> Option<Task> {
        let idx = self.tasks.iter().position(|t| t.id == id)?;
        Some(self.tasks.remove(idx))
    }

    /// Назначает задачу проекту (`Some(pid)`) или «Без проекта» (`None`).
    /// Неизвестный проект игнорируется.
    pub fn assign_task(&mut self, task_id: &str, project_id: Option<&str>) -> bool {
        let valid = match project_id {
            None => true,
            Some(pid) => self.projects.iter().any(|p| p.id == pid),
        };
        if !valid {
            return false;
        }
        let Some(task) = self.tasks.iter_mut().find(|t| t.id == task_id) else {
            return false;
        };
        task.project_id = project_id.map(|s| s.to_string());
        true
    }

    // ---------- Проекты ----------

    /// Создаёт проект. Имя обрезается; пустые и дубликаты (без учёта регистра)
    /// не создаются. Слишком длинные имена (> 40 символов) отклоняются.
    pub fn add_project(&mut self, raw_name: &str) -> ProjectAdd {
        let name = raw_name
            .replace(['\n', '\r', '\t'], " ")
            .trim()
            .to_string();
        if name.is_empty() {
            return ProjectAdd::Empty;
        }
        if name.chars().count() > 40 {
            return ProjectAdd::TooLong;
        }
        if self
            .projects
            .iter()
            .any(|p| p.name.to_lowercase() == name.to_lowercase())
        {
            return ProjectAdd::Duplicate;
        }
        let project = Project {
            id: next_id("p"),
            name,
        };
        self.projects.push(project.clone());
        ProjectAdd::Created(project)
    }

    pub fn project(&self, id: &str) -> Option<&Project> {
        self.projects.iter().find(|p| p.id == id)
    }

    /// Индекс проекта для палитры (1..), «Без проекта» — 0.
    pub fn project_color(&self, project_id: Option<&str>) -> usize {
        match project_id.and_then(|pid| self.projects.iter().position(|p| p.id == pid)) {
            Some(i) => i + 1,
            None => 0,
        }
    }

    // ---------- Счётчики и фильтры ----------

    pub fn active_count(&self) -> usize {
        self.tasks.iter().filter(|t| !t.done).count()
    }

    pub fn done_count(&self) -> usize {
        self.tasks.iter().filter(|t| t.done).count()
    }

    pub fn total_count(&self) -> usize {
        self.tasks.len()
    }

    /// Задачи, прошедшие фильтр, в порядке показа: новые сверху.
    pub fn filtered_tasks(&self, filter: Filter) -> Vec<&Task> {
        self.tasks
            .iter()
            .rev()
            .filter(|t| filter.matches(t))
            .collect()
    }

    /// Группы основного списка: проекты в порядке создания, затем «Без проекта».
    /// Пустые группы (в том числе опустевшие после фильтра) не возвращаются.
    pub fn groups(&self, filter: Filter) -> Vec<Group> {
        let mut groups: Vec<Group> = Vec::new();
        for (i, project) in self.projects.iter().enumerate() {
            let tasks: Vec<Task> = self
                .tasks
                .iter()
                .rev()
                .filter(|t| filter.matches(t) && t.project_id.as_deref() == Some(project.id.as_str()))
                .cloned()
                .collect();
            if !tasks.is_empty() {
                groups.push(Group {
                    project_id: Some(project.id.clone()),
                    title: project.name.clone(),
                    color: i + 1,
                    tasks,
                });
            }
        }
        let inbox: Vec<Task> = self
            .tasks
            .iter()
            .rev()
            .filter(|t| {
                filter.matches(t)
                    && match &t.project_id {
                        None => true,
                        Some(pid) => !self.projects.iter().any(|p| &p.id == pid),
                    }
            })
            .cloned()
            .collect();
        if !inbox.is_empty() {
            groups.push(Group {
                project_id: None,
                title: "Без проекта".to_string(),
                color: 0,
                tasks: inbox,
            });
        }
        groups
    }

    pub fn visible_count(&self, filter: Filter) -> usize {
        self.tasks.iter().filter(|t| filter.matches(t)).count()
    }
}

/// Локальное хранилище: `~/Library/Application Support/local.borba.c/tasks.json`.
/// Запись атомарная: временный файл рядом → fsync → rename.
#[derive(Clone, Debug)]
pub struct Store {
    path: PathBuf,
}

impl Store {
    pub fn new(path: impl Into<PathBuf>) -> Store {
        Store { path: path.into() }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Путь по умолчанию. `DELA_DATA_DIR` позволяет запускать изолированную
    /// копию (тесты интерфейса, скриншот пустого состояния).
    pub fn default_path() -> PathBuf {
        if let Some(dir) = std::env::var_os("DELA_DATA_DIR") {
            if !dir.is_empty() {
                return PathBuf::from(dir).join(DATA_FILE);
            }
        }
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."));
        home.join("Library")
            .join("Application Support")
            .join(APP_SUPPORT_DIR)
            .join(DATA_FILE)
    }

    /// Читает данные. Нет файла — пустой список. Битый JSON не теряется:
    /// файл переименовывается в `tasks.corrupt-<millis>.json`, приложение
    /// стартует с чистым списком.
    pub fn load(&self) -> Data {
        let raw = match fs::read_to_string(&self.path) {
            Ok(s) => s,
            Err(_) => return Data::default(),
        };
        match serde_json::from_str::<Data>(&raw) {
            Ok(mut data) => {
                data.sanitize();
                data
            }
            Err(_) => {
                let backup = self.path.with_file_name(format!(
                    "tasks.corrupt-{}.json",
                    now_millis()
                ));
                let _ = fs::rename(&self.path, backup);
                Data::default()
            }
        }
    }

    pub fn save(&self, data: &Data) -> io::Result<()> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_string_pretty(data)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        let tmp = self.path.with_file_name(format!(
            ".{}.{}.tmp",
            self.path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or(DATA_FILE),
            std::process::id()
        ));
        {
            use std::io::Write;
            let mut f = fs::File::create(&tmp)?;
            f.write_all(json.as_bytes())?;
            f.write_all(b"\n")?;
            f.sync_all()?;
        }
        fs::rename(&tmp, &self.path)?;
        Ok(())
    }
}

/// Приложение = данные + хранилище. Каждая мутация сохраняется сразу.
pub struct App {
    pub data: Data,
    pub store: Store,
}

impl App {
    pub fn open(store: Store) -> App {
        let mut data = store.load();
        data.sanitize();
        App { data, store }
    }

    pub fn open_default() -> App {
        App::open(Store::new(Store::default_path()))
    }

    pub fn persist(&self) -> io::Result<()> {
        self.store.save(&self.data)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app_in(dir: &Path) -> App {
        App::open(Store::new(dir.join(DATA_FILE)))
    }

    fn tmp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("dela-test-{}-{}-{}", tag, std::process::id(), now_millis()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn add_trims_and_ignores_blank() {
        let mut d = Data::default();
        assert_eq!(d.add_task(""), None);
        assert_eq!(d.add_task("   \t \n "), None);
        let id = d.add_task("  купить хлеб  ").unwrap();
        assert_eq!(d.task(&id).unwrap().title, "купить хлеб");
        assert!(!d.task(&id).unwrap().done);
        assert!(d.task(&id).unwrap().project_id.is_none());
        assert_eq!(d.total_count(), 1);
        assert_eq!(d.active_count(), 1);
    }

    #[test]
    fn newest_tasks_come_first() {
        let mut d = Data::default();
        let a = d.add_task("первая").unwrap();
        let b = d.add_task("вторая").unwrap();
        let c = d.add_task("третья").unwrap();
        let ids: Vec<&str> = d.filtered_tasks(Filter::All).iter().map(|t| t.id.as_str()).collect();
        assert_eq!(ids, vec![c.as_str(), b.as_str(), a.as_str()]);
        assert_eq!(d.tasks[0].id, a, "в файле старые задачи первыми");
    }

    #[test]
    fn toggle_done_and_back() {
        let mut d = Data::default();
        let id = d.add_task("задача").unwrap();
        assert_eq!(d.toggle_task(&id), Some(true));
        assert_eq!(d.active_count(), 0);
        assert_eq!(d.done_count(), 1);
        assert_eq!(d.toggle_task(&id), Some(false));
        assert_eq!(d.active_count(), 1);
        assert_eq!(d.toggle_task("нет-такой"), None);
    }

    #[test]
    fn delete_removes_only_target() {
        let mut d = Data::default();
        let a = d.add_task("а").unwrap();
        let b = d.add_task("б").unwrap();
        let removed = d.delete_task(&a).unwrap();
        assert_eq!(removed.id, a);
        assert!(d.task(&a).is_none());
        assert!(d.task(&b).is_some());
        assert!(d.delete_task(&a).is_none());
        assert_eq!(d.total_count(), 1);
    }

    #[test]
    fn filters_select_correct_tasks() {
        let mut d = Data::default();
        let a = d.add_task("активная").unwrap();
        let b = d.add_task("готовая").unwrap();
        d.toggle_task(&b);
        let all: Vec<String> = d.filtered_tasks(Filter::All).iter().map(|t| t.id.clone()).collect();
        assert_eq!(all.len(), 2);
        let active: Vec<String> = d.filtered_tasks(Filter::Active).iter().map(|t| t.id.clone()).collect();
        assert_eq!(active, vec![a.clone()]);
        let done: Vec<String> = d.filtered_tasks(Filter::Done).iter().map(|t| t.id.clone()).collect();
        assert_eq!(done, vec![b.clone()]);
        assert_eq!(d.visible_count(Filter::Done), 1);
        assert_eq!(d.active_count(), 1, "счётчик активных не зависит от фильтра");
        assert_eq!(Filter::from_segment(1), Filter::Active);
        assert_eq!(Filter::Done.segment(), 2);
    }

    #[test]
    fn projects_create_trim_dedupe_and_reject_bad() {
        let mut d = Data::default();
        assert!(matches!(d.add_project("   "), ProjectAdd::Empty));
        let ProjectAdd::Created(p1) = d.add_project("  Работа ") else { panic!() };
        assert_eq!(p1.name, "Работа");
        assert!(matches!(d.add_project("работа"), ProjectAdd::Duplicate));
        assert!(matches!(d.add_project(""), ProjectAdd::Empty));
        let long = "я".repeat(41);
        assert!(matches!(d.add_project(&long), ProjectAdd::TooLong));
        assert_eq!(d.projects.len(), 1);
        let ProjectAdd::Created(p2) = d.add_project("Дом") else { panic!() };
        assert_ne!(p1.id, p2.id);
        assert_eq!(d.projects.len(), 2);
    }

    #[test]
    fn assign_task_project_and_unassign() {
        let mut d = Data::default();
        let ProjectAdd::Created(p) = d.add_project("Работа") else { panic!() };
        let t = d.add_task("отчёт").unwrap();
        assert!(d.assign_task(&t, Some(&p.id)));
        assert_eq!(d.task(&t).unwrap().project_id.as_deref(), Some(p.id.as_str()));
        assert!(!d.assign_task(&t, Some("чужой-id")), "неизвестный проект отклонён");
        assert_eq!(d.task(&t).unwrap().project_id.as_deref(), Some(p.id.as_str()));
        assert!(d.assign_task(&t, None));
        assert!(d.task(&t).unwrap().project_id.is_none());
        assert!(!d.assign_task("нет-задачи", None));
    }

    #[test]
    fn groups_by_project_with_hidden_empty_and_inbox_last() {
        let mut d = Data::default();
        let ProjectAdd::Created(work) = d.add_project("Работа") else { panic!() };
        let ProjectAdd::Created(home) = d.add_project("Дом") else { panic!() };
        let ProjectAdd::Created(empty) = d.add_project("Пустой") else { panic!() };
        let _ = empty;
        let inbox = d.add_task("без проекта").unwrap();
        let t1 = d.add_task("рабочая 1").unwrap();
        let t2 = d.add_task("рабочая 2").unwrap();
        let t3 = d.add_task("домашняя").unwrap();
        d.assign_task(&t1, Some(&work.id));
        d.assign_task(&t2, Some(&work.id));
        d.assign_task(&t3, Some(&home.id));

        let groups = d.groups(Filter::All);
        assert_eq!(groups.len(), 3, "пустой проект скрыт");
        assert_eq!(groups[0].title, "Работа");
        assert_eq!(groups[1].title, "Дом");
        assert_eq!(groups[2].title, "Без проекта");
        assert_eq!(groups[2].tasks[0].id, inbox);
        assert_eq!(groups[0].color, 1);
        assert_eq!(groups[2].color, 0);
        let work_ids: Vec<&str> = groups[0].tasks.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(work_ids, vec![t2.as_str(), t1.as_str()], "новые сверху внутри группы");
    }

    #[test]
    fn filters_work_inside_groups_and_hide_empty_groups() {
        let mut d = Data::default();
        let ProjectAdd::Created(work) = d.add_project("Работа") else { panic!() };
        let ProjectAdd::Created(home) = d.add_project("Дом") else { panic!() };
        let w = d.add_task("работа").unwrap();
        let h = d.add_task("дом").unwrap();
        d.assign_task(&w, Some(&work.id));
        d.assign_task(&h, Some(&home.id));
        d.toggle_task(&h);
        assert_eq!(d.groups(Filter::Active).len(), 1);
        assert_eq!(d.groups(Filter::Active)[0].title, "Работа");
        assert_eq!(d.groups(Filter::Done).len(), 1);
        assert_eq!(d.groups(Filter::Done)[0].title, "Дом");
        assert_eq!(d.groups(Filter::Done)[0].tasks[0].id, h);
        assert!(d.groups(Filter::Done)[0].tasks.iter().all(|t| t.done));
        assert_eq!(d.groups(Filter::All).len(), 2);
        assert_eq!(d.active_count(), 1);
    }

    #[test]
    fn json_roundtrip_keeps_projects_links_and_sound_flag() {
        let mut d = Data::default();
        let ProjectAdd::Created(p) = d.add_project("Учёба") else { panic!() };
        let t = d.add_task("конспект").unwrap();
        d.assign_task(&t, Some(&p.id));
        d.toggle_task(&t);
        d.sound_enabled = false;
        let json = serde_json::to_string_pretty(&d).unwrap();
        assert!(json.contains("\"sound_enabled\": false"));
        assert!(json.contains("\"projects\""));
        assert!(json.contains("\"project_id\""));
        let back: Data = serde_json::from_str(&json).unwrap();
        assert_eq!(back, d);
    }

    #[test]
    fn missing_fields_use_defaults() {
        let d: Data = serde_json::from_str(r#"{"tasks":[{"id":"1","title":"x","done":false}]}"#).unwrap();
        assert!(d.sound_enabled);
        assert_eq!(d.version, SCHEMA_VERSION);
        assert!(d.projects.is_empty());
    }

    #[test]
    fn store_roundtrip_across_reopen() {
        let dir = tmp_dir("store");
        {
            let mut app = app_in(&dir);
            let ProjectAdd::Created(p) = app.data.add_project("Работа") else { panic!() };
            let t = app.data.add_task("сделать отчёт").unwrap();
            app.data.assign_task(&t, Some(&p.id));
            app.data.toggle_task(&t);
            app.data.sound_enabled = false;
            app.persist().unwrap();
        }
        let app2 = app_in(&dir);
        assert_eq!(app2.data.projects.len(), 1);
        assert_eq!(app2.data.projects[0].name, "Работа");
        assert_eq!(app2.data.tasks.len(), 1);
        assert_eq!(app2.data.tasks[0].title, "сделать отчёт");
        assert!(app2.data.tasks[0].done);
        assert_eq!(app2.data.tasks[0].project_id.as_deref(), Some(app2.data.projects[0].id.as_str()));
        assert!(!app2.data.sound_enabled);
        // временных файлов не осталось
        let names: Vec<String> = fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        assert_eq!(names, vec![DATA_FILE.to_string()]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn corrupt_json_is_backed_up_and_not_lost() {
        let dir = tmp_dir("corrupt");
        let path = dir.join(DATA_FILE);
        fs::write(&path, "{ это не json").unwrap();
        let store = Store::new(&path);
        let d = store.load();
        assert_eq!(d.total_count(), 0);
        assert!(!path.exists());
        let backups: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|n| n.starts_with("tasks.corrupt-"))
            .collect();
        assert_eq!(backups.len(), 1);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn default_data_has_sound_on_and_empty_lists() {
        let d = Data::default();
        assert!(d.sound_enabled);
        assert!(d.tasks.is_empty());
        assert!(d.groups(Filter::All).is_empty());
        assert_eq!(d.active_count(), 0);
    }
}
