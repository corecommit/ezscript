# Keep the EzScript editor extensions current for this user.
# Sourced for interactive fish sessions from /etc/fish/conf.d; opt out with:
#   set -Ux EZSCRIPT_SKIP_EDITOR_EXTENSIONS 1
if not set -q EZSCRIPT_SKIP_EDITOR_EXTENSIONS; and test -x /usr/lib/ezscript/sync-editor-extensions
    env EZSCRIPT_QUIET=1 /usr/lib/ezscript/sync-editor-extensions >/dev/null 2>&1; or true
end
