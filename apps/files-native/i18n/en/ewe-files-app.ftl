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

## Look: the preview pane's details
files-type = Type
files-version = Version
files-open = Open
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
files-path-copied = Path copied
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
