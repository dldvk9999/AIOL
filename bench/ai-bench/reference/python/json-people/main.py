import json, sys

def fail():
    print("error: invalid input", file=sys.stderr)
    sys.exit(1)

def main():
    if len(sys.argv) < 2:
        print("usage: json-people <city>", file=sys.stderr)
        sys.exit(2)
    city = sys.argv[1].lower()
    try:
        data = json.loads(sys.stdin.read())
    except ValueError:
        fail()
    if not isinstance(data, list):
        fail()
    people = []
    for p in data:
        if not isinstance(p, dict):
            fail()
        name, age, c, email = p.get("name"), p.get("age"), p.get("city"), p.get("email")
        if not isinstance(name, str) or not isinstance(c, str) or type(age) is not int:
            fail()
        if email is not None and not isinstance(email, str):
            fail()
        people.append((name, age, c, email))
    hits = [p for p in people if p[1] >= 18 and p[2].lower() == city]
    if not hits:
        print("no matches")
        return
    for name, age, _, email in sorted(hits, key=lambda p: (-p[1], p[0])):
        print(f"{name} ({age})" + ("" if email is not None else " [no email]"))

main()
