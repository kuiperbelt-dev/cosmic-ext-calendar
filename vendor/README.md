# Code carried in this repository

Do not edit `cosmic-ext-eds/`, `cosmic-ext-parts/` or `reminders-core/` here. They are copies of code shared with other apps,
made by `tools/sync-shared.sh`; `tools/sync-shared.sh --check` fails when they differ from the source.

| Folder | What it is | Source commit | License |
|---|---|---|---|
| `cosmic-ext-eds/eds-calendar` | Evolution Data Server over D-Bus | cosmic-ext-eds 9be586da867da3c84ee2ebc3274c51806c20efe3 | GPL-3.0-or-later |
| `cosmic-ext-eds/cosmic-ext-alerts` | the alerts package, with its packaging in `cosmic-ext-eds/debian` | the same | GPL-3.0-or-later |
| `cosmic-ext-eds/account-bar` | the warning bar and mark for an online account that is not working | the same | GPL-3.0-or-later |
| `cosmic-ext-eds/mini-month` | the small month of the sidebar and of the date picker | the same | GPL-3.0-or-later |
| `cosmic-ext-eds/anchored` | the card beside the thing it belongs to | the same | GPL-3.0-or-later |
| `reminders-core/` | task model, iCalendar tasks and the quick-add parser | cosmic-ext-listastic d8e2614d4890de591669fc3ee7faec66166efff9 | GPL-3.0-or-later |
| `cosmic-ext-parts/` | menus, drawer, sidebar, search box, empty page and drag and drop shared with our other apps, see its `SOURCE` | not synced here; `tools/copy-to.sh` of cosmic-ext-parts | GPL-3.0-or-later |
| `smithay-clipboard/` | the clipboard library with changes for drops, see its `PATCH.md` and `SOURCE` | not synced here; `tools/copy-to.sh --crate smithay-clipboard` of cosmic-ext-parts | MIT |
| `iced_graphics/` | libcosmic's renderer crate with one change, see its `PATCH.md` | not synced | MIT |

The time zone table in `cosmic-ext-eds/eds-calendar/src/winzones.rs` comes from Unicode CLDR
(Unicode License v3).
