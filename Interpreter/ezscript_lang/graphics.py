"""Window and drawing API for EzScript programs.

tkinter and PIL are optional: when they are not installed (common on
headless servers) this module still imports fine and every window
function raises a clear EzScriptError at *call* time instead of
crashing the interpreter at import time with a ModuleNotFoundError.
"""

import sys
from pathlib import Path

from .errors import EzScriptError
from .builtins import key_states

try:
    import tkinter as tk
    from tkinter import Canvas
    TK_AVAILABLE = True
except ImportError:  # pragma: no cover - depends on the host machine
    tk = None
    Canvas = None
    TK_AVAILABLE = False

try:
    from PIL import Image, ImageTk
    PIL_AVAILABLE = True
except ImportError:  # pragma: no cover - depends on the host machine
    Image = None
    ImageTk = None
    PIL_AVAILABLE = False

# Global window state (single window, like the original interpreter)
window = None
canvas = None
window_objects = []


def _require_tk():
    if not TK_AVAILABLE:
        raise EzScriptError(
            "tkinter is not available on this system; "
            "window functions need it (install python3-tk)")


def _require_window():
    if window is None or canvas is None:
        raise EzScriptError(
            "No window has been created yet; call createWindow(width, "
            "height, title) first")


def _set_default_icon():
    if window:
        try:
            script_dir = Path(__file__).parent.parent
            default_icon = script_dir / "icon.ico"
            if default_icon.exists():
                window.iconbitmap(str(default_icon))
        except Exception:
            pass


# Windows-only: disable maximize button
def _disable_maximize():
    if sys.platform.startswith("win"):
        import ctypes
        hwnd = ctypes.windll.user32.GetParent(window.winfo_id())
        GWL_STYLE = -16
        WS_MAXIMIZEBOX = 0x00010000
        style = ctypes.windll.user32.GetWindowLongW(hwnd, GWL_STYLE)
        style = style & ~WS_MAXIMIZEBOX
        ctypes.windll.user32.SetWindowLongW(hwnd, GWL_STYLE, style)
        ctypes.windll.user32.SetWindowPos(
            hwnd, 0, 0, 0, 0, 0,
            0x0002 | 0x0001 | 0x0020  # SWP_NOMOVE | SWP_NOSIZE | SWP_FRAMECHANGED
        )


def _create_window(width, height, title,
                   resizable=False, always_on_top=False, can_maximize=False):
    global window, canvas, window_objects
    _require_tk()
    try:
        window = tk.Tk()
    except Exception as e:
        raise EzScriptError(
            f"Cannot open a window: {e} (no display available?)")
    window.title(title)
    canvas = Canvas(window, width=width, height=height, bg="white")
    canvas.pack()
    window_objects = []

    # Window properties
    window.resizable(resizable, resizable)
    window.attributes("-topmost", always_on_top)

    # Set default icon
    _set_default_icon()

    # Disable maximize button if needed (Windows only)
    if not can_maximize:
        window.after_idle(_disable_maximize)


def _set_window_title(title):
    _require_window()
    window.title(title)
    return title


def _set_window_size(width, height):
    _require_window()
    window.geometry(f"{width}x{height}")
    return f"{width}x{height}"


def _set_background(color):
    _require_window()
    canvas.config(bg=color)
    return color


def _draw_circle(x, y, radius, color, fill):
    _require_window()
    obj = canvas.create_oval(x - radius, y - radius, x + radius, y + radius,
                             outline=color, fill=fill if fill else "")
    window_objects.append(obj)
    return obj


def _draw_rectangle(x1, y1, x2, y2, color, fill):
    _require_window()
    obj = canvas.create_rectangle(x1, y1, x2, y2,
                                  outline=color, fill=fill if fill else "")
    window_objects.append(obj)
    return obj


def _draw_line(x1, y1, x2, y2, color, width):
    _require_window()
    obj = canvas.create_line(x1, y1, x2, y2, fill=color, width=width)
    window_objects.append(obj)
    return obj


def _draw_text(x, y, text, color, font_size):
    _require_window()
    obj = canvas.create_text(x, y, text=text, fill=color,
                             font=("Arial", font_size))
    window_objects.append(obj)
    return obj


def _load_image(path, x, y, width=None, height=None):
    _require_window()
    if not PIL_AVAILABLE:
        raise EzScriptError(
            "PIL (Pillow) is not installed; loadImage needs it "
            "(install with: pip install Pillow)")
    try:
        img = Image.open(path)
        if width is not None and height is not None:
            img = img.resize((width, height), Image.LANCZOS)

        photo = ImageTk.PhotoImage(img)
        obj = canvas.create_image(x, y, image=photo, anchor=tk.NW)

        if not hasattr(canvas, 'images'):
            canvas.images = []
        canvas.images.append(photo)

        window_objects.append(obj)
        return obj
    except EzScriptError:
        raise
    except Exception as e:
        raise EzScriptError(f"Cannot load image: {e}")


def _clear_window():
    _require_window()
    canvas.delete("all")
    window_objects.clear()
    return "Cleared"


def _update_window():
    _require_window()
    window.update()
    return "Updated"


def _show_window():
    _require_window()
    window.mainloop()
    return "Window shown"


def _close_window():
    _require_window()
    window.destroy()
    return "Window closed"


def _set_window_icon(icon_path):
    _require_window()
    try:
        # Try .ico format first
        if icon_path.endswith('.ico'):
            window.iconbitmap(icon_path)
        else:
            # For PNG, JPG, etc.
            img = Image.open(icon_path)
            photo = ImageTk.PhotoImage(img)
            window.iconphoto(True, photo)
            # Keep reference to prevent garbage collection
            window.icon_image = photo
        return "Icon set"
    except Exception as e:
        raise EzScriptError(f"Cannot set icon: {e}")


def _remove_window_icon():
    _require_window()
    try:
        # Set to blank/default icon
        window.iconbitmap('')
        return "Icon removed"
    except Exception:
        return None


# ==========================
# API wrappers for EzScript
# ==========================

def _api_onKeyDown(*args):
    if len(args) != 2:
        raise EzScriptError("onKeyDown(key, callback) expects 2 arguments")
    key, callback = args
    if not isinstance(key, str):
        raise EzScriptError("onKeyDown: key must be a string")
    if not callable(callback):
        raise EzScriptError("onKeyDown: callback must be a function")
    _require_window()

    def handler(event):
        key_states[key] = True
        callback()

    window.bind(f"<KeyPress-{key}>", lambda e: handler(e))
    return "Callback registered"


def _api_onKeyUp(*args):
    if len(args) != 2:
        raise EzScriptError("onKeyUp(key, callback) expects 2 arguments")
    key, callback = args
    if not isinstance(key, str):
        raise EzScriptError("onKeyUp: key must be a string")
    if not callable(callback):
        raise EzScriptError("onKeyUp: callback must be a function")
    _require_window()

    def handler(event):
        key_states[key] = False
        callback()

    window.bind(f"<KeyRelease-{key}>", lambda e: handler(e))
    return "Callback registered"


def _api_createWindow(*args):
    if len(args) < 3 or len(args) > 6:
        raise EzScriptError("createWindow(width, height, title, resizable?, "
                            "alwaysOnTop?, canMaximize?) expects 3–6 arguments")

    width, height, title = args[0], args[1], args[2]
    resizable = args[3] if len(args) >= 4 else False
    always_on_top = args[4] if len(args) >= 5 else False
    can_maximize = args[5] if len(args) == 6 else False

    if not isinstance(width, (int, float)) or not isinstance(height, (int, float)):
        raise EzScriptError("createWindow: width and height must be numbers")
    if not isinstance(title, str):
        raise EzScriptError("createWindow: title must be a string")
    if not isinstance(resizable, bool):
        raise EzScriptError("createWindow: resizable must be true or false")
    if not isinstance(always_on_top, bool):
        raise EzScriptError("createWindow: alwaysOnTop must be true or false")
    if not isinstance(can_maximize, bool):
        raise EzScriptError("createWindow: canMaximize must be true or false")

    return _create_window(width, height, title, resizable, always_on_top,
                          can_maximize)


def _api_setWindowTitle(*args):
    if len(args) != 1:
        raise EzScriptError("setWindowTitle(title) expects 1 argument")
    if not isinstance(args[0], str):
        raise EzScriptError("setWindowTitle: title must be a string")
    return _set_window_title(args[0])


def _api_setWindowSize(*args):
    if len(args) != 2:
        raise EzScriptError("setWindowSize(width, height) expects 2 arguments")
    width, height = args
    if not isinstance(width, (int, float)) or not isinstance(height, (int, float)):
        raise EzScriptError("setWindowSize: width and height must be numbers")
    return _set_window_size(width, height)


def _api_setBackground(*args):
    if len(args) != 1:
        raise EzScriptError("setBackground(color) expects 1 argument")
    if not isinstance(args[0], str):
        raise EzScriptError("setBackground: color must be a string")
    return _set_background(args[0])


def _api_drawCircle(*args):
    if len(args) < 3 or len(args) > 5:
        raise EzScriptError("drawCircle(x, y, radius, color?, fill?) "
                            "expects 3–5 arguments")
    x, y, radius = args[0], args[1], args[2]
    color = args[3] if len(args) >= 4 else "black"
    fill = args[4] if len(args) == 5 else None

    if not isinstance(x, (int, float)) or not isinstance(y, (int, float)) \
            or not isinstance(radius, (int, float)):
        raise EzScriptError("drawCircle: x, y, radius must be numbers")
    if not isinstance(color, str):
        raise EzScriptError("drawCircle: color must be a string")
    if fill is not None and not isinstance(fill, str):
        raise EzScriptError("drawCircle: fill must be a string or None")
    return _draw_circle(x, y, radius, color, fill)


def _api_drawRectangle(*args):
    if len(args) < 4 or len(args) > 6:
        raise EzScriptError("drawRectangle(x1, y1, x2, y2, color?, fill?) "
                            "expects 4–6 arguments")
    x1, y1, x2, y2 = args[0], args[1], args[2], args[3]
    color = args[4] if len(args) >= 5 else "black"
    fill = args[5] if len(args) == 6 else None

    if not all(isinstance(v, (int, float)) for v in [x1, y1, x2, y2]):
        raise EzScriptError("drawRectangle: x1, y1, x2, y2 must be numbers")
    if not isinstance(color, str):
        raise EzScriptError("drawRectangle: color must be a string")
    if fill is not None and not isinstance(fill, str):
        raise EzScriptError("drawRectangle: fill must be a string or None")
    return _draw_rectangle(x1, y1, x2, y2, color, fill)


def _api_drawLine(*args):
    if len(args) < 4 or len(args) > 6:
        raise EzScriptError("drawLine(x1, y1, x2, y2, color?, width?) "
                            "expects 4–6 arguments")
    x1, y1, x2, y2 = args[0], args[1], args[2], args[3]
    color = args[4] if len(args) >= 5 else "black"
    width = args[5] if len(args) == 6 else 1

    if not all(isinstance(v, (int, float)) for v in [x1, y1, x2, y2]):
        raise EzScriptError("drawLine: x1, y1, x2, y2 must be numbers")
    if not isinstance(color, str):
        raise EzScriptError("drawLine: color must be a string")
    if not isinstance(width, (int, float)):
        raise EzScriptError("drawLine: width must be a number")
    return _draw_line(x1, y1, x2, y2, color, width)


def _api_drawText(*args):
    if len(args) < 3 or len(args) > 5:
        raise EzScriptError("drawText(x, y, text, color?, fontSize?) "
                            "expects 3–5 arguments")

    x, y, text = args[0], args[1], args[2]
    color = args[3] if len(args) >= 4 else "black"
    fontSize = args[4] if len(args) == 5 else 12

    if not all(isinstance(v, (int, float)) for v in [x, y]):
        raise EzScriptError("drawText: x and y must be numbers")
    if not isinstance(text, str):
        raise EzScriptError("drawText: text must be a string")
    if not isinstance(color, str):
        raise EzScriptError("drawText: color must be a string")
    if not isinstance(fontSize, (int, float)):
        raise EzScriptError("drawText: fontSize must be a number")

    return _draw_text(x, y, text, color, fontSize)


def _api_loadImage(*args):
    if len(args) < 3 or len(args) > 5:
        raise EzScriptError("loadImage(path, x, y, width?, height?) "
                            "expects 3–5 arguments")
    path, x, y = args[0], args[1], args[2]
    width = args[3] if len(args) >= 4 else None
    height = args[4] if len(args) == 5 else None

    if not isinstance(path, str):
        raise EzScriptError("loadImage: path must be a string")
    if not isinstance(x, (int, float)) or not isinstance(y, (int, float)):
        raise EzScriptError("loadImage: x and y must be numbers")
    if width is not None and not isinstance(width, (int, float)):
        raise EzScriptError("loadImage: width must be a number or None")
    if height is not None and not isinstance(height, (int, float)):
        raise EzScriptError("loadImage: height must be a number or None")

    return _load_image(path, x, y, width, height)


def _api_clearWindow(*args):
    if len(args) != 0:
        raise EzScriptError("clearWindow() expects 0 arguments")
    return _clear_window()


def _api_updateWindow(*args):
    if len(args) != 0:
        raise EzScriptError("updateWindow() expects 0 arguments")
    return _update_window()


def _api_showWindow(*args):
    if len(args) != 0:
        raise EzScriptError("showWindow() expects 0 arguments")
    return _show_window()


def _api_closeWindow(*args):
    if len(args) != 0:
        raise EzScriptError("closeWindow() expects 0 arguments")
    return _close_window()


def _api_setWindowIcon(*args):
    if len(args) != 1:
        raise EzScriptError("setWindowIcon(path) expects 1 argument")
    path = args[0]
    if not isinstance(path, str):
        raise EzScriptError("setWindowIcon: path must be a string")
    return _set_window_icon(path)


def _api_removeWindowIcon(*args):
    if len(args) != 0:
        raise EzScriptError("removeWindowIcon() expects 0 arguments")
    return _remove_window_icon()


# Everything above, exposed to EzScript expressions.
GRAPHICS_BUILTINS = {
    'createWindow': _api_createWindow,
    'setWindowTitle': _api_setWindowTitle,
    'setWindowSize': _api_setWindowSize,
    'setBackground': _api_setBackground,
    'drawCircle': _api_drawCircle,
    'drawRectangle': _api_drawRectangle,
    'drawLine': _api_drawLine,
    'drawText': _api_drawText,
    'loadImage': _api_loadImage,
    'clearWindow': _api_clearWindow,
    'updateWindow': _api_updateWindow,
    'showWindow': _api_showWindow,
    'closeWindow': _api_closeWindow,
    'setWindowIcon': _api_setWindowIcon,
    'removeWindowIcon': _api_removeWindowIcon,
    'onKeyDown': _api_onKeyDown,
    'onKeyUp': _api_onKeyUp,
}
