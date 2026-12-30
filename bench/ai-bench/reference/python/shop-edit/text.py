"""Splitting input text into lines and fields."""
import re


def content_lines(text):
    """(line number, fields) for each line that is not blank or a `#` comment.

    Lines are counted from 1, a trailing `\\r` is dropped, and fields are separated by
    spaces or tabs.
    """
    out = []
    for n, raw in enumerate(text.split("\n"), 1):
        if raw.endswith("\r"):
            raw = raw[:-1]
        fields = [f for f in re.split(r"[ \t]+", raw) if f]
        if not fields or fields[0].startswith("#"):
            continue
        out.append((n, fields))
    return out


def whole(text, max_digits):
    """The number for 1 to `max_digits` ASCII digits, or None."""
    if not 1 <= len(text) <= max_digits or not all("0" <= c <= "9" for c in text):
        return None
    return int(text)
