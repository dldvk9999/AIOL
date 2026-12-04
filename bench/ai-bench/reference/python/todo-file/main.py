import json, os, sys

USAGE = "usage: todo add <text> | done <id> | remove <id> | list"
FILE = "todo.json"

def usage():
    print(USAGE, file=sys.stderr)
    sys.exit(2)

def load():
    if not os.path.exists(FILE):
        return {"next": 1, "tasks": []}
    with open(FILE) as f:
        return json.load(f)

def save(db):
    with open(FILE, "w") as f:
        json.dump(db, f)

def find(db, arg):
    for t in db["tasks"]:
        if str(t["id"]) == arg:
            return t
    print(f"error: no task {arg}", file=sys.stderr)
    sys.exit(1)

def main():
    args = sys.argv[1:]
    if not args:
        usage()
    cmd, rest = args[0], args[1:]
    db = load()
    if cmd == "add":
        text = " ".join(rest)
        if text == "":
            usage()
        db["tasks"].append({"id": db["next"], "text": text, "done": False})
        print(f"added {db['next']}")
        db["next"] += 1
        save(db)
    elif cmd in ("done", "remove"):
        if not rest:
            usage()
        t = find(db, rest[0])
        if cmd == "done":
            t["done"] = True
            print(f"done {t['id']}")
        else:
            db["tasks"].remove(t)
            print(f"removed {t['id']}")
        save(db)
    elif cmd == "list":
        if not db["tasks"]:
            print("no tasks")
        for t in db["tasks"]:
            print(f"{t['id']} [{'x' if t['done'] else ' '}] {t['text']}")
    else:
        usage()

main()
