#!/usr/bin/env python3
"""Демо-данные «Дел»: 3 проекта и 6 задач (2 выполненные, 4 активные).
Использование:
  seed_demo.py                 -> ~/Library/Application Support/local.borba.c/tasks.json
  seed_demo.py --dir DIR       -> DIR/tasks.json (изолированный запуск)
  seed_demo.py --empty DIR     -> пустой tasks.json для скриншота пустого состояния
"""
import json, os, sys

def main():
    args = sys.argv[1:]
    base = os.path.expanduser("~/Library/Application Support/local.borba.c")
    empty_dir = None
    if "--dir" in args:
        base = args[args.index("--dir") + 1]
    if "--empty" in args:
        empty_dir = args[args.index("--empty") + 1]
        base = empty_dir

    data = {
        "version": 1,
        "sound_enabled": True,
        "projects": [
            {"id": "p-work", "name": "Работа"},
            {"id": "p-home", "name": "Дом"},
            {"id": "p-study", "name": "Учёба"},
        ],
        "tasks": [
            {"id": "t-1", "title": "Починить полку", "done": True, "project_id": "p-home", "created_at": 1767250001000},
            {"id": "t-2", "title": "Ответить на письма", "done": True, "project_id": "p-work", "created_at": 1767250002000},
            {"id": "t-3", "title": "Купить продукты", "done": False, "project_id": "p-home", "created_at": 1767250003000},
            {"id": "t-4", "title": "Собрать отчёт для команды", "done": False, "project_id": "p-work", "created_at": 1767250004000},
            {"id": "t-5", "title": "Записаться к стоматологу", "done": False, "project_id": None, "created_at": 1767250005000},
            {"id": "t-6", "title": "Конспект по алгоритмам", "done": False, "project_id": "p-study", "created_at": 1767250006000},
        ],
    }
    if empty_dir is not None:
        data["projects"] = []
        data["tasks"] = []
    os.makedirs(base, exist_ok=True)
    path = os.path.join(base, "tasks.json")
    tmp = path + ".seed.tmp"
    with open(tmp, "w", encoding="utf-8") as f:
        json.dump(data, f, ensure_ascii=False, indent=2)
        f.write("\n")
    os.replace(tmp, path)
    print(path)

if __name__ == "__main__":
    main()
