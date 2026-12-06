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
## Look: the preview pane's details
# TODO: native review
files-detail-version = ვერსია
files-close-preview = გადახედვის დახურვა (F9)

## Look: quick look
# TODO: native review
files-look-meta = { $index } / { $count } · { $size }
files-open-default = ნაგულისხმევი აპით გახსნა
files-close-esc = დახურვა (Esc)
files-previous = წინა
files-next = შემდეგი
files-cannot-show = ამ ფაილის აქ ჩვენება ვერ ხერხდება.
files-loading = იტვირთება…
files-could-not-read = { $name } ვერ წავიკითხე
files-could-not-open = { $name } ვერ გაიხსნა
files-first-2mb = ნაჩვენებია პირველი 2 მბ.
files-read-as = წაკითხულია როგორც { $encoding }.
files-md-preview = გადახედვა
files-md-source = წყარო
files-first-pages = ნაჩვენებია { $count } გვერდიდან პირველი 60.
files-play = დაკვრა
files-pause = პაუზა
files-mute = ხმის გამორთვა
files-unmute = ხმის ჩართვა
files-back-15 = 15 წამით უკან
files-forward-15 = 15 წამით წინ

## Look: search
# TODO: native review
files-search = ძიება
files-search-close = ძიების დახურვა
files-search-everywhere = ყველგან ძიება
files-search-in = ძიება: { $place } და მისი საქაღალდეები
files-search-anything = ყველაფერი
files-search-folders = საქაღალდეები
files-search-images = სურათები
files-search-videos = ვიდეოები
files-search-audio = აუდიო
files-search-documents = დოკუმენტები
files-search-archives = არქივები
files-search-code = კოდი
files-search-any-time = ნებისმიერ დროს
files-search-today = დღეს
files-search-week = ამ კვირაში
files-search-month = ამ თვეში
files-search-year = წელს
files-search-any-size = ნებისმიერი ზომა
files-search-small = 1 მბ-ზე ნაკლები
files-search-medium = 1–100 მბ
files-search-big = 100 მბ-ზე მეტი
files-search-hidden = დამალული ფაილებიც
files-plocate-yes = იყენებს plocate-ს: მთელი კომპიუტერი, სწრაფად
files-plocate-no = plocate არ არის დაყენებული
files-search-everywhere-label = ყველგან
files-search-in-root = { $place } და მისი საქაღალდეები
files-search-last-days = ბოლო { $days } დღე
files-back-to-folder = საქაღალდეში დაბრუნება
files-search-title = ძიება: { $query }
files-search-status = { $count } შედეგი{ $running ->
        [yes] …
       *[no] {""}
    } „{ $query }“{ $everywhere ->
        [yes] {" "}ყველგან
       *[no] {""}
    }
files-nothing-found = ვერაფერი მოიძებნა
files-searching = ვეძებ…
files-col-where = სად
files-narrow-down = დავიწროება

## Until phase 2 lands
files-soon = ამ ვერსიაში ჯერ არ არის

## Menus (phase 2b)
# TODO: native review
files-open = გახსნა
files-open-in-new-tab = ახალ ჩანართში გახსნა
files-open-in-new-window = ახალ ფანჯარაში გახსნა
files-open-in-other-pane = მეორე პანელში გახსნა
files-quick-look = სწრაფი დათვალიერება
files-open-with = გახსნა სხვა აპით…
files-extract-here = აქ ამოღება
files-extract-to = ამოღება სხვაგან…
files-make-app = აპად ქცევა
files-run = გაშვება…
files-set-wallpaper = ფონად დაყენება
files-compress = შეკუმშვა…
files-cut = ამოჭრა
files-copy = კოპირება
files-paste = ჩასმა
files-paste-into = საქაღალდეში ჩასმა
files-copy-to = კოპირება „{ $name }“-ში
files-move-to = გადატანა „{ $name }“-ში
files-rename = გადარქმევა
files-rename-many = გადარქმევა…
files-create-link = ბმულის შექმნა
files-create-links = ბმულების შექმნა
files-copy-path = მისამართის კოპირება
files-copy-paths = მისამართების კოპირება
files-open-terminal = ტერმინალში გახსნა
files-move-to-trash = ნაგავში გადატანა
files-properties = თვისებები
files-restore = აღდგენა
files-install-now = ახლავე დაყენება
files-try-again = ხელახლა ცდა
files-remove-app = აპის წაშლა
files-remove-apps = { $count } აპის წაშლა
files-hide-app = აპის დამალვა
files-hide-apps = { $count } აპის დამალვა
files-cancel-install = დაყენების გაუქმება
files-cancel-installs = { $count } დაყენების გაუქმება
files-select-all = ყველას მონიშვნა
files-get-apps = აპების მოძიება…
files-refresh = განახლება
files-new-file = ახალი ფაილი
files-empty-file = ცარიელი ფაილი
files-view = ხედი
files-duplicate-tab = ჩანართის დუბლირება
files-move-to-new-window = ახალ ფანჯარაში გადატანა
files-close-tab = ჩანართის დახურვა
files-close-other-tabs = სხვა ჩანართების დახურვა
files-disconnect = გათიშვა
files-eject = უსაფრთხოდ ამოღება
files-sync-keep = შენახვა თქვენს ანგარიშში…
files-sync-settings = სინქრონიზაციის პარამეტრები…
files-send-to = გაგზავნა: { $name }
files-send-to-phone = ტელეფონზე გაგზავნა

## What the menus say back
# TODO: native review
files-wallpaper-set = ფონი დაყენდა
files-sync-opening = ewe Sync იხსნება…
files-sync-could-not-open = ewe Sync ვერ გაიხსნა
files-sync-missing = ewe Sync დაყენებული არ არის
files-your-phone = თქვენი ტელეფონი
files-sending-to = იგზავნება: { $name }…
files-sent-one = გაიგზავნა: { $name }
files-sent-many = { $count } ფაილი გაიგზავნა: { $name }
files-sent-some = { $sent }; { $asked }-დან { $failed } ვერ გაიგზავნა
files-send-failed = ვერ გაიგზავნა: { $name }
files-restore-first = გასახსნელად ჯერ აღადგინეთ
files-compressing = იკუმშება…
files-created = შეიქმნა „{ $name }“
files-extracted = ამოღებულია „{ $name }“
files-komble-opening = Komble იხსნება…
files-now-opens = { $kind } ახლა { $app }-ით იხსნება

## Dialogs: Properties
# TODO: native review
files-n-items = { $count } ელემენტი
files-about = შესახებ
files-permissions = უფლებები
files-open-with-tab = გახსნა აპით
files-size = ზომა
files-where = სად
files-link-to = ბმული
files-type = ტიპი
files-modified = შეცვლილია
files-accessed = გახსნილია
files-changed = განახლებულია
files-on = დისკი
files-free-of = {" "}· { $total }-დან თავისუფალია { $free }
files-counting = ითვლება…
files-n-files = { $count } ფაილი
files-n-folders = { $count } საქაღალდე
files-owner = მფლობელი
files-group = ჯგუფი
files-others = სხვები
files-mode = რეჟიმი
files-perm-none = არაფერი
files-perm-read = წაკითხვა
files-perm-read-write = წაკითხვა და ჩაწერა
files-can-open = გახსნა შეიძლება
files-can-run = გაშვება შეიძლება
files-only-owner = ამის შეცვლა მხოლოდ მფლობელს შეუძლია.
files-type-opens-with = ამ ტიპის ფაილები ({ $kind }) იხსნება აპით: { $app }.
files-type-opens-with-none = ამ ტიპის ფაილებს ({ $kind }) ჯერ აპი არ აქვს.
files-no-app-says = არცერთი აპი არ ხსნის ამ ტიპს.
files-always-use-app = ყოველთვის ამ აპით
files-done = მზადაა

## Dialogs: Open with
# TODO: native review
files-open-with-title = გახსნა აპით
files-choose-app-for = აირჩიეთ აპი „{ $name }“-ისთვის.
files-default = ნაგულისხმევი
files-other-apps = სხვა აპები…
files-find-app = აპის ძიება
files-no-app-named = ასეთი სახელის აპი არ არის
files-no-app-yet = ამას ჯერ არცერთი აპი არ ხსნის
files-komble-can-find = Komble იპოვის.
files-always-use = { $kind } ფაილებისთვის ყოველთვის ეს აპი
files-find-in-komble = აპის ძიება Komble-ში…

## Dialogs: Compress, archives, Extract to, Run
# TODO: native review
files-compress-title = შეკუმშვა
files-compress-desc = { $count } ელემენტი ერთ არქივში, მათ გვერდით.
files-archive-name = არქივის სახელი
files-archive-default = არქივი
files-zip-hint = ყველგან იხსნება.
files-tar-gz-hint = კლასიკა Linux-ისთვის.
files-tar-zst-hint = სწრაფი და პატარა; Linux-ისთვის.
files-7z-hint = ყველაზე პატარა ფაილები; გასახსნელად 7-Zip სჭირდება.
files-create = შექმნა
files-reading-archive = არქივი იკითხება…
files-archive-summary = { $count } ფაილი · ამოღებისას { $size }
files-and-more = და სხვა…
files-extract-makes-folder = „აქ ამოღება“ შექმნის არქივის სახელის საქაღალდეს.
files-extract-makes-root = „აქ ამოღება“ შექმნის საქაღალდეს „{ $root }“.
files-extracting = ამოიღება…
files-extract-to-title = „{ $name }“-ის ამოღება
files-extract-to-desc = საქაღალდე, სადაც ამოიღება. თუ არ არსებობს, შეიქმნება.
files-folder = საქაღალდე
files-extract = ამოღება
files-is-a-program = „{ $name }“ პროგრამაა
files-appimage-desc = AppImage პირდაპირ ფაილიდან ეშვება. Komble-ს შეუძლია მისი დაყენება, რომ გამშვებში გამოჩნდეს და განახლდეს.
files-program-desc = გაუშვით, ან ნახეთ, რა არის შიგნით. გაუშვით მხოლოდ სანდო პროგრამები.
files-show-text = ტექსტის ჩვენება
files-run-terminal = ტერმინალში გაშვება
files-install-komble = Komble-ით დაყენება
files-run-button = გაშვება
## Devices: drives, phones, servers (phase 2c)
# TODO: native review
files-connecting = { $name }: უკავშირდება…
files-ejecting = { $name }: გამოღება…
files-disconnecting = { $name }: გათიშვა…
files-connecting-to = უკავშირდება { $uri }…
files-connected = დაკავშირებულია
files-disconnected = გათიშულია
files-safe-to-remove = შეგიძლიათ ამოიღოთ
files-could-not = ეს ვერ მოხერხდა
files-not-in-reach = { $name } ახლოს არ არის. განბლოკეთ და შეამოწმეთ, იმავე Wi-Fi-ზეა თუ არა.
files-connect-in-sync = ჯერ დააკავშირეთ { $name } ewe Sync-ში
files-eject-button = გამოღება
files-unmount = გათიშვა
files-connect-desc = აკრიფეთ მისამართი. თუ სერვერს პაროლი სჭირდება, გკითხავთ.
files-scheme-smb = Windows-ის საზიარო
files-scheme-sftp = SSH
files-scheme-ftp = FTP
files-scheme-davs = WebDAV
files-address = მისამართი
files-for-example = მაგალითად { $hint }
files-sign-in = შესვლა
files-guest = დაკავშირება სახელის გარეშე (სტუმარი)
files-user-name = მომხმარებლის სახელი
files-domain = დომენი
files-password = პაროლი
files-remember-password = პაროლის დამახსოვრება
files-server-question = კითხვა სერვერისგან

## Applications and eep (phase 2c)
# TODO: native review
files-app-one = აპი
files-n-installing = ყენდება { $count }
files-n-not-installed = არ დაყენებულა { $count }
files-updating = ახლდება…
files-waiting = ელოდება…
files-finishing = სრულდება…
files-not-installed = არ დაყენებულა
files-installing = ყენდება…
files-installing-percent = ყენდება { $percent }%
files-from-pacman = Arch-ის პაკეტი
files-from-appimage = AppImage
files-from-steam = Steam
files-from-flatpak = Flatpak
files-from-local = თქვენი საკუთარი გამშვები
files-from-system = ამ კომპიუტერზე
files-update-ewe = { $name }-ის გასახსნელად განაახლეთ ewe: მას მოაქვს eep, აპების მმართველი
files-waiting-other = { $name } ელოდება სხვა დაყენების დასრულებას
files-still-installing = { $name } ჯერ კიდევ ყენდება
files-still-installing-at = { $name } ჯერ კიდევ ყენდება ({ $percent }%)
files-opening = { $name } იხსნება…
files-installing-name = { $name } ყენდება…
files-installed-name = { $name } დაყენებულია
files-making = { $name } აპად იქცევა…
files-already-making = { $name } უკვე აპად იქცევა
files-in-applications = { $name } აპლიკაციებშია
files-more-programs = { $name }-ს ერთზე მეტი პროგრამა აქვს
files-choose = არჩევა…
files-not-an-app = { $name } აპად ვერ იქცა
files-removing-one = { $name } იშლება…
files-removing-many = იშლება { $count } აპი…
files-not-removed = { $name } არ წაიშალა: { $why }
files-app-not-removed = აპი არ წაიშალა
files-cancelled-installing = { $name }-ის დაყენება გაუქმდა
files-cancelled-installing-many = გაუქმდა { $count } აპის დაყენება
files-hid = დაიმალა { $name }
files-removed-verb = წაიშალა { $name }
files-removed-verb-many = წაიშალა { $count } აპი
files-which-starts = რომელი უშვებს { $name }-ს?
files-more-than-one-program = „{ $archive }“-ს ერთზე მეტი პროგრამა აქვს.
files-make-the-app = აპის შექმნა

## The Install view (phase 2c)
# TODO: native review
files-install-name = { $name }-ის დაყენება
files-the-app = აპი
files-not-an-app-title = აპი არ არის
files-file-not-app = ეს ფაილი აპი არ არის
files-install-needs-eep = დასაყენებლად განაახლეთ ewe: მას მოაქვს eep, აპების მმართველი
files-not-on-this-computer = ის ამ კომპიუტერზე არ არის (ბარათი სხვა კომპიუტერიდანაა)
files-version = ვერსია { $version }
files-to-download = ჩამოსატვირთია { $size }
files-getting-ready = მზადდება…
files-finishing-password = სრულდება… (ითხოვს ადმინისტრატორის პაროლს)
files-installing-at = ყენდება… { $percent }%
files-bytes-of = { $done } / { $total }
files-installed = დაყენებულია
files-already-installed = უკვე დაყენებულია
files-could-not-install = ვერ დაყენდა
files-install-note = ის აპლიკაციებში მოხვდება, ამ კომპიუტერის ყველა მომხმარებლისთვის: დაყენება ადმინისტრატორის პაროლს ითხოვს.
files-close = დახურვა
files-add-to-applications = აპლიკაციებში დამატება
files-install = დაყენება
files-not-now = ახლა არა
files-hide = დამალვა
