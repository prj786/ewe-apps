# ewe Files — every word on screen, as the 0.7.0 page said it.

## The top bar
files-show-places = Show places
files-hide-places = Hide places
files-places = Places
files-new-tab = New tab
files-search-tip = Search (Ctrl+Shift+F)
files-split-tip = Split view (F3)
files-preview-tip = Preview pane (F9)
files-new-window-tip = New window (Ctrl+N)
files-more = More
files-operations = Operations
files-split-view = Split view
files-close-split = Close split view
files-preview = Preview
files-hide-preview = Hide the preview
files-new-window = New window
files-no-room-split = Not enough room for two panes

## The places panel
files-group-places = Places
files-group-cloud = Cloud
files-group-synced = Synced
files-group-bookmarks = Bookmarks
files-group-devices = Devices
files-group-other = Other
files-set-up = Set up
files-connect = Connect
files-connect-server = Connect to a server…
files-connect-title = Connect to a server
files-place-setup = Sign in to your ewe account in ewe Sync
files-home = Home
files-file-system = File system
files-trash = Trash

## The toolbar
files-back = Back
files-forward = Forward
files-up-tip = Up (Alt+Up)
files-filter = Filter
files-filter-tip = Filter (Ctrl+F)
files-new-folder = New folder
files-new-folder-tip = New folder (Ctrl+Shift+N)
files-show-hidden = Show hidden files
files-hide-hidden = Hide hidden files
files-show-hidden-tip = Show hidden files (Ctrl+H)
files-hide-hidden-tip = Hide hidden files (Ctrl+H)
files-grid = Grid
files-list = List
files-grid-tip = Grid (Ctrl+1)
files-list-tip = List (Ctrl+2)
files-sort-by-name = Sort by name
files-sort-by-modified = Sort by modified
files-sort-by-size = Sort by size
files-sort-by-type = Sort by type
files-descending = Descending

## The list
files-col-name = Name
files-col-modified = Modified
files-col-size = Size
files-col-type = Type
files-today = Today
files-kind-folder = Folder
files-kind-image = Image
files-kind-video = Video
files-kind-audio = Audio
files-kind-pdf = PDF
files-kind-text = Text
files-kind-code = Code
files-kind-archive = Archive
files-kind-document = Document
files-kind-sheet = Spreadsheet
files-kind-slides = Presentation
files-kind-font = Font
files-kind-disk = Disk image
files-kind-executable = Program
files-kind-package = App package
files-kind-app = App
files-kind-other = File

## Empty states and errors
files-folder-empty = This folder is empty
files-trash-empty = Trash is empty
files-nothing-matches = Nothing matches “{ $query }”
files-apps-hint = Apps you get from Komble or the ewe website appear here.
files-go-home = Go home
files-app-not-folder = This is an app, not a folder

## The status line
files-folder-one = folder
files-file-one = file
files-empty = Empty
files-selected = { $count } selected
files-free = { $size } free

## The preview pane
files-nothing-selected = Nothing selected
files-nothing-selected-hint = Select one file to see it here.

## Operations: the panel (ops-panel.tsx)
files-ops-clear = Clear finished
files-op-pause = Pause
files-op-resume = Resume
files-op-stop = Stop
files-op-dismiss = Dismiss
files-op-queued = Getting ready…
files-op-waiting = Waiting for your answer
files-op-done-bytes = { $size } · done
files-op-done-items = { $count -> 
    [one] { $count } item
   *[other] { $count } items
} · done
files-op-failed = Failed
files-op-stopped = Stopped
files-op-of = { $done } of { $total }
files-op-paused = paused
files-op-speed = { $speed }/s
files-op-left = { $time } left
files-span-seconds = { $n }s
files-span-minutes = { $n } min
files-span-hours = { $h } h { $m } min

## Operations: what they say when they end
files-op-went-wrong = Something went wrong
files-undo = Undo
files-nothing-to-undo = Nothing to undo
files-undid = Undid: { $label }
files-copied-one = Copied “{ $name }”
files-copied-many = Copied { $count } items
files-moved-one = Moved “{ $name }”
files-moved-many = Moved { $count } items
files-cut-one = Cut “{ $name }”
files-cut-many = Cut { $count } items
files-trashed-one = Moved “{ $name }” to Trash
files-trashed-many = Moved { $count } items to Trash
files-trash-failed = Could not move to Trash
files-removed-one = Removed { $name }
files-removed-many = Removed { $count } apps
files-hid-one = Hid { $name }
files-hid-many = Hid { $count } apps
files-cancelled-one = Cancelled installing { $name }
files-cancelled-many = Cancelled installing { $count } apps
files-installing-one = Installing the app…
files-installing-many = Installing { $count } apps…
files-show = Show
files-apps-stay = Apps stay in Applications
files-apps-stay-remove = Apps stay in Applications. To remove one, use Remove app.
files-nothing-to-paste = Nothing to paste
files-path-copied = Path copied
files-name-slash = A name cannot contain /
files-renamed-many = Renamed { $count } items
files-renamed-some = Renamed { $done }, { $failed } failed
files-new-folder-name = New folder
files-new-file-name = New file

## Operations: a name clash (ConflictDialog)
files-conflict-replace-title = Replace “{ $name }”?
files-conflict-merge-title = Merge folder “{ $name }”?
files-conflict-file-desc = A file with that name is already there.
files-conflict-folder-desc = A folder with that name is already there. Merging puts the files into it; you will be asked about files inside that clash.
files-conflict-there = Already there
files-conflict-copying = Copying in
files-conflict-moving = Moving in
files-conflict-all = Do this for every clash in this operation
files-conflict-stop = Stop
files-conflict-skip = Skip
files-conflict-keep-both = Keep both
files-conflict-replace = Replace
files-conflict-merge = Merge

## Operations: confirmations (ConfirmDialog)
files-cancel = Cancel
files-cannot-undo = This cannot be undone.
files-delete-forever = Delete forever
files-delete-one-title = Delete “{ $name }” forever?
files-delete-many-title = Delete { $count } items forever?
files-empty-trash = Empty Trash
files-empty-trash-title = Empty Trash?
files-empty-trash-desc = { $count ->
    [one] { $count } item
   *[other] { $count } items
} will be deleted for good.

## Operations: Rename many (RenameManyDialog)
files-rename-many-title = Rename { $count } items
files-rename-many-desc = The extension stays as it is. { "{n}" } in a name is where the number goes.
files-rename-find = Find
files-rename-replace = Replace with
files-rename-before = Add before
files-rename-after = Add after
files-rename-numbering = Numbering
files-rename-off = Off
files-rename-start = Start at
files-rename-case = Case
files-rename-keep = Keep
files-rename-lower = lower
files-rename-upper = UPPER
files-rename-title-case = Title
files-rename-more = and { $count } more…
files-rename-problems = { $count } of the new names clash or are not allowed.
files-rename-action = Rename
files-rename-action-n = Rename { $count }

## The Trash view's columns
files-col-original = Original location
files-col-deleted = Deleted

## Until phase 2 lands
files-soon = Not in this build yet
