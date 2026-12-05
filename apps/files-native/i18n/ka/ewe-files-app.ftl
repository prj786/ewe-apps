# ewe Files — ქართული. ყველა სტრიქონი ელოდება მშობლიურ გადამოწმებას.
# TODO: native review

## The top bar
files-show-places = ადგილების ჩვენება
files-hide-places = ადგილების დამალვა
files-places = ადგილები
files-new-tab = ახალი ჩანართი
files-search-tip = ძიება (Ctrl+Shift+F)
files-split-tip = გაყოფილი ხედი (F3)
files-preview-tip = გადახედვის პანელი (F9)
files-new-window-tip = ახალი ფანჯარა (Ctrl+N)
files-more = მეტი
files-operations = ოპერაციები
files-split-view = გაყოფილი ხედი
files-close-split = გაყოფილი ხედის დახურვა
files-preview = გადახედვა
files-hide-preview = გადახედვის დამალვა
files-new-window = ახალი ფანჯარა
files-no-room-split = ორი პანელისთვის ადგილი არ არის

## The places panel
files-group-places = ადგილები
files-group-cloud = ღრუბელი
files-group-synced = სინქრონიზებული
files-group-bookmarks = სანიშნეები
files-group-devices = მოწყობილობები
files-group-other = სხვა
files-set-up = მოწყობა
files-connect = დაკავშირება
files-connect-server = სერვერთან დაკავშირება…
files-connect-title = სერვერთან დაკავშირება
files-place-setup = შედით თქვენს ewe ანგარიშში ewe Sync-ში
files-home = სახლი
files-file-system = ფაილური სისტემა
files-trash = ნაგავი

## The toolbar
files-back = უკან
files-forward = წინ
files-up-tip = ზემოთ (Alt+Up)
files-filter = ფილტრი
files-filter-tip = ფილტრი (Ctrl+F)
files-new-folder = ახალი საქაღალდე
files-new-folder-tip = ახალი საქაღალდე (Ctrl+Shift+N)
files-show-hidden = დამალული ფაილების ჩვენება
files-hide-hidden = დამალული ფაილების დამალვა
files-show-hidden-tip = დამალული ფაილების ჩვენება (Ctrl+H)
files-hide-hidden-tip = დამალული ფაილების დამალვა (Ctrl+H)
files-grid = ბადე
files-list = სია
files-grid-tip = ბადე (Ctrl+1)
files-list-tip = სია (Ctrl+2)
files-sort-by-name = სახელით დალაგება
files-sort-by-modified = ცვლილების თარიღით დალაგება
files-sort-by-size = ზომით დალაგება
files-sort-by-type = ტიპით დალაგება
files-descending = კლებადობით

## The list
files-col-name = სახელი
files-col-modified = შეცვლილია
files-col-size = ზომა
files-col-type = ტიპი
files-today = დღეს
files-kind-folder = საქაღალდე
files-kind-image = სურათი
files-kind-video = ვიდეო
files-kind-audio = აუდიო
files-kind-pdf = PDF
files-kind-text = ტექსტი
files-kind-code = კოდი
files-kind-archive = არქივი
files-kind-document = დოკუმენტი
files-kind-sheet = ცხრილი
files-kind-slides = პრეზენტაცია
files-kind-font = შრიფტი
files-kind-disk = დისკის ანაბეჭდი
files-kind-executable = პროგრამა
files-kind-package = აპის პაკეტი
files-kind-app = აპი
files-kind-other = ფაილი

## Empty states and errors
files-folder-empty = ეს საქაღალდე ცარიელია
files-trash-empty = ნაგავი ცარიელია
files-nothing-matches = „{ $query }“-ს არაფერი ემთხვევა
files-apps-hint = აქ გამოჩნდება აპები, რომლებსაც Komble-დან ან ewe-ს საიტიდან იღებთ.
files-go-home = სახლში
files-app-not-folder = ეს აპია, არა საქაღალდე

## The status line
files-folder-one = საქაღალდე
files-file-one = ფაილი
files-empty = ცარიელია
files-selected = არჩეულია { $count }
files-free = თავისუფალია { $size }

## The preview pane
files-nothing-selected = არაფერია არჩეული
files-nothing-selected-hint = აირჩიეთ ერთი ფაილი, რომ აქ ნახოთ.

## Operations: the panel (ops-panel.tsx)
# TODO: native review
files-ops-clear = დასრულებულების გასუფთავება
files-op-pause = პაუზა
files-op-resume = გაგრძელება
files-op-stop = შეჩერება
files-op-dismiss = დახურვა
files-op-queued = მზადდება…
files-op-waiting = თქვენს პასუხს ელოდება
files-op-done-bytes = { $size } · დასრულდა
files-op-done-items = { $count } ელემენტი · დასრულდა
files-op-failed = ვერ შესრულდა
files-op-stopped = შეჩერდა
files-op-of = { $done } / { $total }
files-op-paused = პაუზაზეა
files-op-speed = { $speed }/წმ
files-op-left = დარჩა { $time }
files-span-seconds = { $n } წმ
files-span-minutes = { $n } წთ
files-span-hours = { $h } სთ { $m } წთ

## Operations: what they say when they end
# TODO: native review
files-op-went-wrong = რაღაც შეცდომა მოხდა
files-undo = დაბრუნება
files-nothing-to-undo = დასაბრუნებელი არაფერია
files-undid = დაბრუნდა: { $label }
files-copied-one = დაკოპირდა „{ $name }“
files-copied-many = დაკოპირდა { $count } ელემენტი
files-moved-one = გადავიდა „{ $name }“
files-moved-many = გადავიდა { $count } ელემენტი
files-cut-one = ამოიჭრა „{ $name }“
files-cut-many = ამოიჭრა { $count } ელემენტი
files-trashed-one = „{ $name }“ ნაგავში გადავიდა
files-trashed-many = { $count } ელემენტი ნაგავში გადავიდა
files-trash-failed = ნაგავში გადატანა ვერ მოხერხდა
files-removed-one = წაიშალა { $name }
files-removed-many = წაიშალა { $count } აპი
files-hid-one = დაიმალა { $name }
files-hid-many = დაიმალა { $count } აპი
files-cancelled-one = { $name }-ის დაყენება გაუქმდა
files-cancelled-many = { $count } აპის დაყენება გაუქმდა
files-installing-one = აპი ყენდება…
files-installing-many = { $count } აპი ყენდება…
files-show = ჩვენება
files-apps-stay = აპები აპლიკაციებში რჩება
files-apps-stay-remove = აპები აპლიკაციებში რჩება. წასაშლელად გამოიყენეთ „აპის წაშლა“.
files-nothing-to-paste = ჩასასმელი არაფერია
files-path-copied = გზა დაკოპირდა
files-name-slash = სახელი ვერ შეიცავს /-ს
files-renamed-many = გადაერქვა { $count } ელემენტს
files-renamed-some = გადაერქვა { $done }-ს, { $failed } ვერ
files-new-folder-name = ახალი საქაღალდე
files-new-file-name = ახალი ფაილი

## Operations: a name clash (ConflictDialog)
# TODO: native review
files-conflict-replace-title = ჩავანაცვლო „{ $name }“?
files-conflict-merge-title = გავაერთიანო საქაღალდე „{ $name }“?
files-conflict-file-desc = ამ სახელით ფაილი უკვე არსებობს.
files-conflict-folder-desc = ამ სახელით საქაღალდე უკვე არსებობს. გაერთიანება ფაილებს მასში ჩაყრის; შიგნით დამთხვევებზე ცალკე გკითხავთ.
files-conflict-there = უკვე არის
files-conflict-copying = კოპირდება
files-conflict-moving = გადადის
files-conflict-all = ასე მოიქეცი ამ ოპერაციის ყველა დამთხვევაზე
files-conflict-stop = შეჩერება
files-conflict-skip = გამოტოვება
files-conflict-keep-both = ორივეს დატოვება
files-conflict-replace = ჩანაცვლება
files-conflict-merge = გაერთიანება

## Operations: confirmations (ConfirmDialog)
# TODO: native review
files-cancel = გაუქმება
files-cannot-undo = ამის დაბრუნება შეუძლებელია.
files-delete-forever = სამუდამოდ წაშლა
files-delete-one-title = წავშალო „{ $name }“ სამუდამოდ?
files-delete-many-title = წავშალო { $count } ელემენტი სამუდამოდ?
files-empty-trash = ნაგვის დაცლა
files-empty-trash-title = დავცალო ნაგავი?
files-empty-trash-desc = { $count } ელემენტი სამუდამოდ წაიშლება.

## Operations: Rename many (RenameManyDialog)
# TODO: native review
files-rename-many-title = { $count } ელემენტის გადარქმევა
files-rename-many-desc = გაფართოება იგივე რჩება. { "{n}" } სახელში ნომრის ადგილია.
files-rename-find = ძიება
files-rename-replace = ჩანაცვლება
files-rename-before = წინ დამატება
files-rename-after = ბოლოს დამატება
files-rename-numbering = ნუმერაცია
files-rename-off = გამორთ.
files-rename-start = დაწყება
files-rename-case = რეგისტრი
files-rename-keep = უცვლელი
files-rename-lower = პატარა
files-rename-upper = დიდი
files-rename-title-case = სათაური
files-rename-more = და კიდევ { $count }…
files-rename-problems = ახალი სახელებიდან { $count } ემთხვევა ან დაუშვებელია.
files-rename-action = გადარქმევა
files-rename-action-n = გადარქმევა ({ $count })

## The Trash view's columns
# TODO: native review
files-col-original = საწყისი ადგილი
files-col-deleted = წაშლილია

## Until phase 2 lands
files-soon = ამ ვერსიაში ჯერ არ არის
