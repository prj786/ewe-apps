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
## Look: the preview pane's details
files-detail-version = Version
files-close-preview = Close the preview (F9)

## Look: quick look
files-look-meta = { $index } of { $count } · { $size }
files-open-default = Open with the default app
files-close-esc = Close (Esc)
files-previous = Previous
files-next = Next
files-cannot-show = This file cannot be shown here.
files-loading = Loading…
files-could-not-read = Could not read { $name }
files-could-not-open = Could not open { $name }
files-first-2mb = Showing the first 2 MB.
files-read-as = Read as { $encoding }.
files-md-preview = Preview
files-md-source = Source
files-first-pages = Showing the first 60 of { $count } pages.
files-play = Play
files-pause = Pause
files-mute = Mute
files-unmute = Unmute
files-back-15 = Skip back 15 seconds
files-forward-15 = Skip forward 15 seconds

## Look: search
files-search = Search
files-search-close = Close search
files-search-everywhere = Search everywhere
files-search-in = Search in { $place } and its folders
files-search-anything = Anything
files-search-folders = Folders
files-search-images = Images
files-search-videos = Videos
files-search-audio = Audio
files-search-documents = Documents
files-search-archives = Archives
files-search-code = Code
files-search-any-time = Any time
files-search-today = Today
files-search-week = This week
files-search-month = This month
files-search-year = This year
files-search-any-size = Any size
files-search-small = Under 1 MB
files-search-medium = 1–100 MB
files-search-big = Over 100 MB
files-search-hidden = Hidden files too
files-plocate-yes = Uses plocate: the whole machine, fast
files-plocate-no = plocate is not installed
files-search-everywhere-label = Everywhere
files-search-in-root = In { $place } and its folders
files-search-last-days = last { $days } days
files-back-to-folder = Back to the folder
files-search-title = Search: { $query }
files-search-status = { $count ->
        [one] { $count } result
       *[other] { $count } results
    }{ $running ->
        [yes] …
       *[no] {""}
    } for “{ $query }”{ $everywhere ->
        [yes] {" "}everywhere
       *[no] {""}
    }
files-nothing-found = Nothing found
files-searching = Searching…
files-col-where = Where
files-narrow-down = Narrow down

## Until phase 2 lands
files-soon = Not in this build yet

## Menus (phase 2b: App.tsx's entry, background, place, device and tab menus)
files-open = Open
files-open-in-new-tab = Open in new tab
files-open-in-new-window = Open in new window
files-open-in-other-pane = Open in the other pane
files-quick-look = Quick look
files-open-with = Open with…
files-extract-here = Extract here
files-extract-to = Extract to…
files-make-app = Make an app
files-run = Run…
files-set-wallpaper = Set as wallpaper
files-compress = Compress…
files-cut = Cut
files-copy = Copy
files-paste = Paste
files-paste-into = Paste into folder
files-copy-to = Copy to “{ $name }”
files-move-to = Move to “{ $name }”
files-rename = Rename
files-rename-many = Rename…
files-create-link = Create link
files-create-links = Create links
files-copy-path = Copy path
files-copy-paths = Copy paths
files-open-terminal = Open in Terminal
files-move-to-trash = Move to Trash
files-properties = Properties
files-restore = Restore
files-install-now = Install now
files-try-again = Try again
files-remove-app = Remove app
files-remove-apps = Remove { $count } apps
files-hide-app = Hide app
files-hide-apps = Hide { $count } apps
files-cancel-install = Cancel install
files-cancel-installs = Cancel { $count } installs
files-select-all = Select all
files-get-apps = Get apps…
files-refresh = Refresh
files-new-file = New file
files-empty-file = Empty file
files-view = View
files-duplicate-tab = Duplicate tab
files-move-to-new-window = Move to new window
files-close-tab = Close tab
files-close-other-tabs = Close other tabs
files-disconnect = Disconnect
files-eject = Eject safely
files-sync-keep = Keep in your account…
files-sync-settings = Sync settings…
files-send-to = Send to { $name }
files-send-to-phone = Send to phone

## What the menus say back
files-wallpaper-set = Wallpaper set
files-sync-opening = Opening ewe Sync…
files-sync-could-not-open = Could not open ewe Sync
files-sync-missing = ewe Sync is not installed
files-your-phone = your phone
files-sending-to = Sending to { $name }…
files-sent-one = Sent to { $name }
files-sent-many = Sent { $count } files to { $name }
files-sent-some = { $sent }; { $failed } of { $asked } could not be sent
files-send-failed = Could not send to { $name }
files-restore-first = Restore it first to open it
files-compressing = Compressing…
files-created = Created “{ $name }”
files-extracted = Extracted “{ $name }”
files-komble-opening = Komble is opening…
files-now-opens = { $app } now opens { $kind }

## Dialogs: Properties
files-n-items = { $count } items
files-about = About
files-permissions = Permissions
files-open-with-tab = Open with
files-size = Size
files-where = Where
files-link-to = Link to
files-type = Type
files-modified = Modified
files-accessed = Accessed
files-changed = Changed
files-on = On
files-free-of = {" "}· { $free } free of { $total }
files-counting = Counting…
files-n-files = { $count ->
    [one] { $count } file
   *[other] { $count } files
}
files-n-folders = { $count ->
    [one] { $count } folder
   *[other] { $count } folders
}
files-owner = Owner
files-group = Group
files-others = Others
files-mode = Mode
files-perm-none = None
files-perm-read = Read
files-perm-read-write = Read and write
files-can-open = Can open
files-can-run = Can run
files-only-owner = Only the owner can change these.
files-type-opens-with = Files of this type ({ $kind }) open with { $app }.
files-type-opens-with-none = Files of this type ({ $kind }) open with no app yet.
files-no-app-says = No app says it opens this type.
files-always-use-app = Always use this app
files-done = Done

## Dialogs: Open with
files-open-with-title = Open with
files-choose-app-for = Choose an app for “{ $name }”.
files-default = Default
files-other-apps = Other apps…
files-find-app = Find an app
files-no-app-named = No app with that name
files-no-app-yet = No app opens this yet
files-komble-can-find = Komble can find one.
files-always-use = Always use this app for { $kind } files
files-find-in-komble = Find an app in Komble…

## Dialogs: Compress, archives, Extract to, Run
files-compress-title = Compress
files-compress-desc = { $count ->
    [one] { $count } item into one archive, next to them.
   *[other] { $count } items into one archive, next to them.
}
files-archive-name = Archive name
files-archive-default = Archive
files-zip-hint = Opens everywhere.
files-tar-gz-hint = The classic for Linux.
files-tar-zst-hint = Fast and small; for Linux.
files-7z-hint = Smallest files; needs 7-Zip to open.
files-create = Create
files-reading-archive = Reading the archive…
files-archive-summary = { $count ->
    [one] { $count } file · { $size } unpacked
   *[other] { $count } files · { $size } unpacked
}
files-and-more = and more…
files-extract-makes-folder = Extract here makes a folder named after the archive.
files-extract-makes-root = Extract here makes the folder “{ $root }”.
files-extracting = Extracting…
files-extract-to-title = Extract “{ $name }” to
files-extract-to-desc = The folder to unpack into. It is created when it does not exist.
files-folder = Folder
files-extract = Extract
files-is-a-program = “{ $name }” is a program
files-appimage-desc = AppImages run straight from the file. Komble can install it so it shows up in the launcher and gets updates.
files-program-desc = Run it, or look at what is inside. Only run programs you trust.
files-show-text = Show the text
files-run-terminal = Run in a terminal
files-install-komble = Install with Komble
files-run-button = Run
## Devices: drives, phones, servers (phase 2c)
files-connecting = Connecting { $name }…
files-ejecting = Ejecting { $name }…
files-disconnecting = Disconnecting { $name }…
files-connecting-to = Connecting to { $uri }…
files-connected = Connected
files-disconnected = Disconnected
files-safe-to-remove = Safe to remove
files-could-not = Could not do that
files-not-in-reach = { $name } isn’t in reach. Unlock it and check that it is on the same Wi-Fi.
files-connect-in-sync = Connect { $name } in ewe Sync first
files-eject-button = Eject
files-unmount = Unmount
files-connect-desc = Type the address. You will be asked for a password if the server needs one.
files-scheme-smb = Windows share
files-scheme-sftp = SSH
files-scheme-ftp = FTP
files-scheme-davs = WebDAV
files-address = Address
files-for-example = For example { $hint }
files-sign-in = Sign in
files-guest = Connect without a name (guest)
files-user-name = User name
files-domain = Domain
files-password = Password
files-remember-password = Remember the password
files-server-question = A question from the server

## Applications and eep (phase 2c)
files-app-one = app
files-n-installing = { $count } installing
files-n-not-installed = { $count } not installed
files-updating = Updating…
files-waiting = Waiting…
files-finishing = Finishing…
files-not-installed = Not installed
files-installing = Installing…
files-installing-percent = Installing { $percent }%
files-from-pacman = Arch package
files-from-appimage = AppImage
files-from-steam = Steam
files-from-flatpak = Flatpak
files-from-local = Your own launcher entry
files-from-system = On this computer
files-update-ewe = To open { $name }, update ewe: it brings eep, the app manager
files-waiting-other = { $name } is waiting for another install to finish
files-still-installing = { $name } is still installing
files-still-installing-at = { $name } is still installing ({ $percent }%)
files-opening = Opening { $name }…
files-installing-name = Installing { $name }…
files-installed-name = { $name } is installed
files-making = Making { $name } an app…
files-already-making = Already making { $name } an app
files-in-applications = { $name } is in Applications
files-more-programs = { $name } has more than one program
files-choose = Choose…
files-not-an-app = { $name } did not become an app
files-removing-one = Removing { $name }…
files-removing-many = Removing { $count } apps…
files-not-removed = { $name } was not removed: { $why }
files-app-not-removed = The app was not removed
files-cancelled-installing = Cancelled installing { $name }
files-cancelled-installing-many = Cancelled installing { $count } apps
files-hid = Hid { $name }
files-removed-verb = Removed { $name }
files-removed-verb-many = Removed { $count } apps
files-which-starts = Which one starts { $name }?
files-more-than-one-program = “{ $archive }” has more than one program.
files-make-the-app = Make the app

## The Install view (phase 2c)
files-install-name = Install { $name }
files-the-app = The app
files-not-an-app-title = Not an app
files-file-not-app = This file is not an app
files-install-needs-eep = To install it, update ewe: it brings eep, the app manager
files-not-on-this-computer = It is not on this computer (the card came from another one)
files-version = Version { $version }
files-to-download = { $size } to download
files-getting-ready = Getting ready…
files-finishing-password = Finishing… (it asks for an administrator’s password)
files-installing-at = Installing… { $percent }%
files-bytes-of = { $done } of { $total }
files-installed = Installed
files-already-installed = Already installed
files-could-not-install = It could not be installed
files-install-note = It goes into Applications, for everyone on this computer: installing asks for an administrator’s password.
files-close = Close
files-add-to-applications = Add to Applications
files-install = Install
files-not-now = Not now
files-hide = Hide
