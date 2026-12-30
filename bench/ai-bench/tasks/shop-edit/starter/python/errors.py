"""The error that stops the program when an input file is wrong."""


class ShopError(Exception):
    """A problem on one line of an input file; main prints it as `error: <path>:<line>: <message>`."""

    def __init__(self, line, message):
        super().__init__(message)
        self.line = line
        self.message = message
