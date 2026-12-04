# Keep the EzScript editor extensions current for this user.
# Runs at login from /etc/profile.d; opt out with:
#   export EZSCRIPT_SKIP_EDITOR_EXTENSIONS=1
if [ -n "${EZSCRIPT_SKIP_EDITOR_EXTENSIONS:-}" ]; then
    return 0 2>/dev/null || exit 0
fi
if [ -x /usr/lib/ezscript/sync-editor-extensions ]; then
    EZSCRIPT_QUIET=1 /usr/lib/ezscript/sync-editor-extensions >/dev/null 2>&1 || true
fi
