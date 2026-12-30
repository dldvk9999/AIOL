// Splitting input text into lines and fields.

/**
 * [line number, fields] for each line that is not blank or a `#` comment.
 * Lines are counted from 1, a trailing `\r` is dropped, and fields are separated by spaces or tabs.
 */
export function contentLines(text: string): [number, string[]][] {
  const out: [number, string[]][] = [];
  text.split("\n").forEach((raw, i) => {
    if (raw.endsWith("\r")) raw = raw.slice(0, -1);
    const fields = raw.split(/[ \t]+/).filter((f) => f !== "");
    if (fields.length === 0 || fields[0].startsWith("#")) return;
    out.push([i + 1, fields]);
  });
  return out;
}

/** The number for 1 to `maxDigits` ASCII digits, or null. */
export function whole(text: string, maxDigits: number): number | null {
  if (text.length < 1 || text.length > maxDigits || !/^[0-9]+$/.test(text)) return null;
  return Number(text);
}
