import datetime, re, sys

FIELDS = [(0, 59, None), (0, 23, None), (1, 31, None),
          (1, 12, ["JAN", "FEB", "MAR", "APR", "MAY", "JUN", "JUL", "AUG", "SEP", "OCT", "NOV", "DEC"]),
          (0, 7, ["SUN", "MON", "TUE", "WED", "THU", "FRI", "SAT"])]
DAYS = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"]


def fail(msg):
    print("error: " + msg, file=sys.stderr)
    sys.exit(2)


def value(text, lo, hi, names):
    if re.fullmatch(r"[0-9]+", text):
        v = int(text)
    elif names and text.upper() in names:
        v = names.index(text.upper()) + lo
    else:
        raise ValueError(text)
    if not lo <= v <= hi:
        raise ValueError(text)
    return v


def field(text, lo, hi, names):
    out = set()
    for item in text.split(","):
        base, slash, step = item.partition("/")
        if slash:
            if not re.fullmatch(r"[0-9]+", step) or int(step) < 1:
                raise ValueError(item)
            n = int(step)
        else:
            n = 1
        if base == "*":
            a, b = lo, hi
        elif "-" in base:
            x, _, y = base.partition("-")
            a, b = value(x, lo, hi, names), value(y, lo, hi, names)
            if a > b:
                raise ValueError(item)
        else:
            a = value(base, lo, hi, names)
            b = hi if slash else a
        out.update(range(a, b + 1, n))
    return out


def main():
    if len(sys.argv) != 4:
        fail("usage: cron-next <schedule> <start> <count>")
    parts = sys.argv[1].split()
    if len(parts) != 5 or not re.fullmatch(r" *[^ ]+( +[^ ]+){4} *", sys.argv[1]):
        fail("invalid schedule")
    try:
        sets = [field(p, *FIELDS[i]) for i, p in enumerate(parts)]
    except ValueError:
        fail("invalid schedule")
    minutes, hours, doms, months, dows = sets
    if 7 in dows:
        dows.add(0)
    restricted = parts[2] != "*" and parts[4] != "*"

    start_text = sys.argv[2]
    if not re.fullmatch(r"[0-9]{4}-[0-9]{2}-[0-9]{2} [0-9]{2}:[0-9]{2}", start_text):
        fail("invalid start")
    try:
        start = datetime.datetime.strptime(start_text, "%Y-%m-%d %H:%M")
    except ValueError:
        fail("invalid start")
    if not 1900 <= start.year <= 2999:
        fail("invalid start")

    if not re.fullmatch(r"[0-9]+", sys.argv[3]) or not 1 <= int(sys.argv[3]) <= 1000:
        fail("invalid count")
    count = int(sys.argv[3])

    def day_matches(d):
        dow = (d.weekday() + 1) % 7  # Sunday = 0
        in_dom, in_dow = d.day in doms, dow in dows
        return (in_dom or in_dow) if restricted else (in_dom and in_dow)

    out = []
    day = start.date()
    end = datetime.date(3000, 1, 1)
    hm = sorted((h, m) for h in hours for m in minutes)
    while day < end and len(out) < count:
        if day.month in months and day_matches(day):
            for h, m in hm:
                t = datetime.datetime(day.year, day.month, day.day, h, m)
                if t > start:
                    out.append(t)
                    if len(out) == count:
                        break
        day += datetime.timedelta(days=1)
    for t in out:
        print(t.strftime("%Y-%m-%d %H:%M ") + DAYS[t.weekday()])
    if len(out) < count:
        print("no more")


main()
