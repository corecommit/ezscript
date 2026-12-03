"""Console standard library: functions available in every EzScript program.

Only pure/console builtins live here. The window and drawing functions
are contributed by :mod:`ezscript_lang.graphics`, which works with or
without tkinter/PIL being installed, so headless machines can still run
console programs.

``key_states`` lives here (not in graphics) because it is a plain dict
shared with the keyboard bindings; graphics.py imports it from here
instead of the other way round, which keeps the import graph acyclic.
"""

import random
from datetime import datetime

# Live keyboard state, shared with the graphics key bindings.
key_states = {}


def _current_time():
    return datetime.now().strftime("%H:%M:%S")


def _current_date():
    return datetime.now().strftime("%Y-%m-%d")


def _current_datetime():
    return datetime.now().strftime("%Y-%m-%d %H:%M:%S")


def _timestamp():
    return int(datetime.now().timestamp())


BUILTINS = {
    'len': len,
    'str': str,
    'int': int,
    'float': float,
    'bool': bool,
    'abs': abs,
    'max': max,
    'min': min,
    'sum': sum,
    'round': round,
    'range': range,
    'list': list,
    'dict': dict,
    'set': set,
    'tuple': tuple,
    'type': type,
    'sorted': sorted,
    'reversed': reversed,
    'enumerate': enumerate,
    'zip': zip,
    'all': all,
    'any': any,
    'input': input,
    'random': random.randint,
    'choice': random.choice,
    'shuffle': random.shuffle,
    'randrange': random.randrange,
    'uniform': random.uniform,
    'current_time': _current_time,
    'current_date': _current_date,
    'current_datetime': _current_datetime,
    'timestamp': _timestamp,
    'keyStates': key_states,
}
