## Login screen (docs/design/LOGIN_SCREEN.md). Write for players: say what
## happened and what to do; never show addresses, codes or raw errors here.

login-tagline = A Veloren world of our own
login-first-visit = New here? Choose a name and a password: that is your account, and your characters stay with it.

## Servers
login-server-main-name = World of Veldria
login-server-main-description = The persistent world: characters and progress are kept.
login-server-test-name = World of Veldria
login-server-test-description = New versions are tried out here before a release. Characters and the world may be reset.
# Tag after the name of the test world and the line under it: what it means for players
login-server-test-tag = Test
login-server-test-note = Test world: characters and the world may be reset
login-server-custom-name = Other server
login-server-singleplayer-name = Singleplayer
login-change-server = Change

## Server status
login-status-checking = Checking the server…
login-status-online = Server is up
login-status-offline = Server is not answering
login-status-unknown = Server status unknown
login-status-auth-offline = Login server is not answering
login-status-version = Server version: { $version }
login-version-differs-title = Your game version differs from the server's
login-version-differs-body = The server runs { $server }, you have { $client }. Get the server's version on the site.

## Form
login-mode-login = Log in
login-mode-create = New player
login-name = Player name
login-name-hint = 3 to 32 characters: Latin letters, digits, _ and -
login-name-hint-other = Latin letters, digits, _ and -
login-name-hint-create = Other players see you by it. 3 to 32 characters: Latin letters, digits, _ and -
login-password = Password
login-password-hint = Your account's password. Forgot it? Ask the server admin
login-password-other = Password
login-password-hint-other = Only if the server asks for one
login-repeat = Repeat password
login-password-hint-create = At least 8 characters. It cannot be recovered
login-remember = Remember password
login-play = Play
login-create = Create and play
login-playing-as = Logging in as { $name }

## Footer
login-settings = Settings
login-site = Website
login-quit = Quit
login-version = Version { $version }

## Progress
login-stage-connecting = Connecting to the server…
login-stage-retry = No answer, trying again ({ $attempt } of { $total })…
login-stage-version = Checking versions…
login-stage-auth = Checking name and password…
login-stage-create = Creating your account…
login-stage-loading = Loading the world…
login-stage-starting = Preparing the world…
login-stage-plugins = Loading server add-ons…
login-stage-graphics = Preparing graphics: { $done } of { $total }
login-stage-singleplayer = Starting the world…
login-stage-singleplayer-generating = Creating the world: { $percent }%
login-cancel = Cancel

## Login server approval
login-trust-title = Unknown login server
login-trust-body = This server checks passwords through { $auth }. Continue only if you trust it: your password will be sent there.
login-trust-accept = Trust and log in

## Checks of the form
login-error-name-empty = Enter a name
login-error-name-short = Too short: at least { $min } characters
login-error-name-long = Too long: at most { $max } characters
login-error-name-chars = Only Latin letters, digits, _ and -
login-error-name-reserved = This name is reserved: choose another one
login-error-name-rejected = The server does not accept this name: use 3 to 32 Latin letters, digits, _ or -
login-error-password-empty = Enter your password
login-error-password-wrong = Wrong password
login-error-password-short = Too short: at least { $min } characters
login-error-repeat-empty = Type the password again
login-error-repeat-mismatch = The passwords do not match
login-error-name-taken = This name is taken. Choose another one, or log in if it is yours
login-error-no-account = There is no account with this name. Check the name or create one: “New player”

## Problems: title and what to do
login-problem-retry = Try again
login-problem-download = Download
login-problem-change-server = Change server
login-problem-rate-title = Too many attempts
login-problem-rate-body = Try again in { $minutes } min.
login-problem-rate-body-soon = Try again a bit later.
login-problem-auth-down-title = The login server is not answering
login-problem-auth-down-body = Passwords cannot be checked right now. Try again in a minute.
login-problem-unreachable-title = The server is not answering
login-problem-unreachable-body = It may be restarting or turned off. Try again in a minute.
login-problem-not-found-title = Server not found
login-problem-not-found-body = Check the server address in the connection settings.
login-problem-timeout-title = The server did not answer in time
login-problem-timeout-body = The network or the server may be overloaded. Try again in a minute.
login-problem-version-title = This server needs another game version
login-problem-version-body = The server runs { $server }, you have { $client }. Download the matching version on the site.
login-problem-version-body-unknown = Your game version does not fit this server. Download the current version on the site.
login-problem-full-title = The server is full
login-problem-full-body = All places are taken. Try again later.
login-problem-whitelist-title = No access to this server
login-problem-whitelist-body = Only players on its list can join. Ask the server admin.
login-problem-banned-title = You are banned from this server
login-problem-banned-until = Until { $date }.
login-problem-kicked-title = You were disconnected from the server
login-problem-shutdown-title = The server shut down
login-problem-shutdown-body = It may be restarting. Try again in a minute.
login-problem-lost-title = The connection to the server was lost
login-problem-lost-body = Check your internet connection and try again.
login-problem-untrusted-title = Login cancelled
login-problem-untrusted-body = The login server was not approved.
login-problem-no-registration-title = Accounts cannot be created here
login-problem-no-registration-body = Log in with the name and password you already have.
login-problem-other-title = Could not log in
login-problem-other-body = The details are in the game log (voxygen.log).
login-problem-message-title = Disconnected

## Server selection
login-servers-title = Server
login-servers-saved = Saved addresses
login-servers-address = Server address
login-servers-address-hint = For example: example.org or 1.2.3.4:14004
login-servers-use = Use this address
login-servers-delete = Delete
login-servers-singleplayer = Singleplayer
login-servers-credits = Credits
login-back = Back

## Settings
login-settings-title = Settings
login-settings-language = Language
login-settings-scale = Interface size
login-settings-scale-auto = Auto
login-settings-scale-hint = Auto follows the window height.
login-settings-scale-too-big = Sizes that do not fit this window are turned off.
login-settings-display = Display
login-settings-windowed = Window
login-settings-fullscreen = Fullscreen
login-settings-sound = Sound
login-settings-mute = Sound off
login-settings-master = Overall volume
login-settings-music = Music
login-settings-effects = Effects
login-settings-more = More settings are in the game, in the Esc menu.
