// The error that stops the program when an input file is wrong.

/** A problem on one line of an input file; main prints it as `error: <path>:<line>: <message>`. */
export class ShopError extends Error {
  line: number;
  constructor(line: number, message: string) {
    super(message);
    this.line = line;
  }
}
