"""Exception types used across the EzScript interpreter."""


class EzScriptError(Exception):
    """Runtime error raised for any EzScript-level failure."""

    def __init__(self, message, line_number=None):
        self.message = message
        self.line_number = line_number
        super().__init__(self.message)


class Return(Exception):
    """Raised by `return` to unwind to the enclosing function call."""

    def __init__(self, value):
        self.value = value


class Break(Exception):
    """Raised by `break` inside a loop."""


class Continue(Exception):
    """Raised by `continue` inside a loop."""
