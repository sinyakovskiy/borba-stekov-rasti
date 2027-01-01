-- Дамп дерева доступности процесса по PID (для UI-проверок).
on dumpElem(e, depth)
  set out to {}
  set rr to "?"
  try
    set rr to (role of e) as text
  end try
  set nm to ""
  try
    set nm to (title of e) as text
  end try
  set ds to ""
  try
    set ds to (description of e) as text
  end try
  set vv to ""
  try
    set vv to (value of e) as text
  end try
  set ps to ""
  try
    set pp to position of e
    set ps to ((item 1 of pp) as text) & "," & ((item 2 of pp) as text)
  end try
  set sz to ""
  try
    set ss to size of e
    set sz to ((item 1 of ss) as text) & "x" & ((item 2 of ss) as text)
  end try
  if depth <= 8 then
    set end of out to (depth as text) & "|" & rr & "|" & nm & "|" & ds & "|" & ps & "|" & sz & "|" & vv
  end if
  try
    set kids to UI elements of e
    repeat with k in kids
      set out to out & my dumpElem(k, depth + 1)
    end repeat
  end try
  return out
end dumpElem

on run argv
  set targetPid to (item 1 of argv) as integer
  tell application "System Events"
    set p to first process whose unix id is targetPid
    set w to window 1 of p
    return my dumpElem(w, 0)
  end tell
end run
