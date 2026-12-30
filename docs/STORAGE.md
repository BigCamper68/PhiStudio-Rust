# Workspace storage

Open **Settings → Storage and recovery** in a managed workspace. **Refresh**
recalculates usage in the background. Sizes are sums of file lengths. The
space available for cleanup can be smaller than the category total. A scan
skips symbolic links and warns when some entries could not be measured.

## Manual cleanup

Choose a category and review the estimated size before confirming. Deletion
is permanent. PhiStudio checks the selection again and asks for a new scan
if the candidates changed. Close other editor instances using this workspace
and finish active transfers before retrying a busy operation.

- **Clear cache** removes room downloads, cached release notes and catalog data,
  and rotates the audio analysis cache. An analyzer can keep the old directory
  alive until it finishes.
- **Temporary files** covers abandoned staging directories, interrupted model
  downloads, inactive resource Undo backups and old desktop scratch directories.
- **Unused working copies** covers verified duplicates created by version
  restores. The saved project, current working copy and recovery references
  are protected. Changed files and copies without matching version objects stay.
- **Removed plugins** clears retired packages. Plugin settings and personal
  data are separate. A pending catalog update keeps its rollback package.
- **Downloaded models** and **unused editor sounds** require manual confirmation.
  Separation downloads missing models on demand. Imported sounds referenced
  by saved or current sound packs stay on disk.

Use **Scan project resources** to review media in the open project. Use
**Version history** for project-specific version retention and cleanup.

## Automatic cleanup

Automatic cleanup is enabled by default. The editor schedules a check at
startup, daily while running, after leaving a room, after switching away
from a version working copy and after changing the policy.

| Setting | Default | Range |
| --- | ---: | ---: |
| Room cache limit | 512 MiB | 16–8192 MiB |
| Completed room downloads | 7 days | 1–90 days |
| Partial room downloads | 48 hours | 1–168 hours |
| Removed plugins | 7 days | 1–90 days |

Newer room files have priority under the size limit. A verified cache hit
refreshes the file's age. Temporary files and verified duplicate working
copies are eligible as soon as they are inactive. Disabling scheduled cleanup
leaves normal session teardown and startup recovery in place, including the
existing expiration of project deletion Undo after restart.
