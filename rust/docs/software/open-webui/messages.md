# Open WebUI — messages

The literal message text or shape this software returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

**Interpretation used:** the literal strings in the backend's own enumerations —
`ERROR_MESSAGES` and `MESSAGES` in `backend/open_webui/constants.py`, the `WEBHOOK_MESSAGES`
enum, and the multi-line startup guard in `env.py`. Template members are shown with their
placeholder. Anything the backend relays verbatim from an upstream provider is out of scope
here (that belongs to the provider's own folder).

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| Startup exit | `WEBUI_SECRET_KEY is not set. It is a hard requirement when authentication is enabled.\nThe supported start methods set or auto-generate it for you: use start.sh (Linux/macOS), start_windows.bat (Windows), or \`open-webui serve\`.\nIf you start the backend another way (e.g. invoking uvicorn directly, which is unsupported), you must set WEBUI_SECRET_KEY yourself to a long random value.\nSee https://docs.openwebui.com/reference/env-configuration#webui_secret_key` | Startup aborts (SystemExit) because auth is on and the secret key is unset | Use a supported start script or set the env var | `backend/open_webui/env.py:817-825` |
| Startup | `dotenv not installed, skipping...` | `dotenv` import failed; no `.env` is loaded | Set env vars another way | `backend/open_webui/env.py:44` |
| Startup | `Invalid audit level: <value>. Error: <e>` | `AUDIT_LOG_LEVEL` did not parse; falls back to `AuditLevel.NONE` | Fix the value | `backend/open_webui/main.py:745-746` |
| Startup | `CUDA unavailable (USE_CUDA_DOCKER=true), falling back to CPU: <exc>` | CUDA requested but unavailable; `USE_CUDA_DOCKER` forced to `false` | Expect CPU inference | `backend/open_webui/env.py:57-63` |
| Config warning | `OPENAI_API_CONFIGS must be a JSON object, ignoring` | `OPENAI_API_CONFIGS` parsed but is not a dict | Fix the JSON | `backend/open_webui/config.py:346-347` |
| Config warning | `OPENAI_API_CONFIGS is not valid JSON, ignoring` | `OPENAI_API_CONFIGS` failed to decode | Fix the JSON | `backend/open_webui/config.py:348-349` |
| Config warning | `Error loading TOOL_SERVER_CONNECTIONS: <e>` | `TOOL_SERVER_CONNECTIONS` failed to decode; falls back to `[]` | Fix the JSON | `backend/open_webui/config.py:376-378` |
| 200 | `The model '<model>' has been added successfully.` | `MESSAGES.MODEL_ADDED` | None | `backend/open_webui/constants.py:28` |
| 200 | `The model '<model>' has been deleted successfully.` | `MESSAGES.MODEL_DELETED` | None | `backend/open_webui/constants.py:29` |
| webhook | `New user signed up: <username>` / `New user signed up` | `WEBHOOK_MESSAGES.USER_SIGNUP` | None | `backend/open_webui/constants.py:34` |
| 400 | `Something went wrong :/` | `ERROR_MESSAGES.DEFAULT` with an empty error | Inspect server logs | `backend/open_webui/constants.py:18` |
| 400 | `[ERROR: File name is too long.]` | errno `ENAMETOOLONG` from an `OSError` | Rename/shorten | `backend/open_webui/constants.py:7` |
| 400 | `[ERROR: The server is out of storage space.]` | errno `ENOSPC` | Free space | `backend/open_webui/constants.py:8` |
| 400 | `[ERROR: Server storage quota exceeded.]` | errno `EDQUOT` | Raise quota | `backend/open_webui/constants.py:9` |
| 400 | `[ERROR: Server storage is not writable.]` | errno `EACCES` / `EPERM` / `EROFS` | Fix permissions / mount | `backend/open_webui/constants.py:10-12` |
| 400 | `[ERROR: <fallback>]` | Generic `Exception` with a fallback supplied | Inspect | `backend/open_webui/constants.py:22` |
| 400 | `[ERROR: <err>]` | A non-exception truthy error value | Inspect | `backend/open_webui/constants.py:23` |
| 400 | `Required environment variable not found. Terminating now.` | `ENV_VAR_NOT_FOUND` — **declared but unreferenced in the backend** | Do not treat as live | `backend/open_webui/constants.py:42` |
| 400/500 | `Oops! Something went wrong while creating your account. Please try again later. If the issue persists, contact support for assistance.` | `CREATE_USER_ERROR` | Retry later | `backend/open_webui/constants.py:43` |
| 400/500 | `Oops! Something went wrong. We encountered an issue while trying to delete the user. Please give it another shot.` | `DELETE_USER_ERROR` | Retry | `backend/open_webui/constants.py:44` |
| 400 | `Uh-oh! This email does not match the email your provider is registered with. Please check your email and try again.` | `EMAIL_MISMATCH` | Re-check the email | `backend/open_webui/constants.py:45` |
| 400 | `Uh-oh! This email is already registered. Sign in with your existing account or choose another email to start anew.` | `EMAIL_TAKEN` | Use another email | `backend/open_webui/constants.py:46` |
| 400 | `Uh-oh! This username is already registered. Please choose another username.` | `USERNAME_TAKEN` | Choose another | `backend/open_webui/constants.py:47` |
| 400 | `Uh-oh! The password you entered is too long. Please make sure your password is less than 72 bytes long.` | `PASSWORD_TOO_LONG` | Shorten (72-byte bcrypt cap) | `backend/open_webui/constants.py:48-50` |
| 400 | `Uh-oh! This command is already registered. Please choose another command string.` | `COMMAND_TAKEN` | Choose another | `backend/open_webui/constants.py:51` |
| 400 | `Uh-oh! This file is already registered. Please choose another file.` | `FILE_EXISTS` | Choose another | `backend/open_webui/constants.py:52` |
| 400 | `Uh-oh! This id is already registered. Please choose another id string.` | `ID_TAKEN` | Choose another | `backend/open_webui/constants.py:54` |
| 400 | `Uh-oh! This model id is already registered. Please choose another model id string.` | `MODEL_ID_TAKEN` | Choose another | `backend/open_webui/constants.py:55` |
| 400 | `Uh-oh! This name tag is already registered. Please choose another name tag string.` | `NAME_TAG_TAKEN` | Choose another | `backend/open_webui/constants.py:56` |
| 400 | `The model id is too long. Please make sure your model id is less than 256 characters long.` | `MODEL_ID_TOO_LONG` | Shorten | `backend/open_webui/constants.py:57` |
| 401 | `Your session has expired or the token is invalid. Please sign in again.` | `INVALID_TOKEN` | Re-authenticate | `backend/open_webui/constants.py:59` |
| 401 | `The email or password provided is incorrect. Please check for typos and try logging in again.` | `INVALID_CRED` | Re-check credentials | `backend/open_webui/constants.py:60` |
| 401 | `Sign-in with your identity provider failed. Please contact your administrator for assistance.` | `OAUTH_LOGIN_FAILED` | Contact the admin | `backend/open_webui/constants.py:61` |
| 400 | `The email format you entered is invalid. Please double-check and make sure you're using a valid email address (e.g., yourname@example.com).` | `INVALID_EMAIL_FORMAT` | Fix the email | `backend/open_webui/constants.py:62` |
| 401 | `The password provided is incorrect. Please check for typos and try again.` | `INCORRECT_PASSWORD` | Re-check | `backend/open_webui/constants.py:63` |
| 401 | `Your provider has not provided a trusted header. Please contact your administrator for assistance.` | `INVALID_TRUSTED_HEADER` | Contact the admin | `backend/open_webui/constants.py:64-66` |
| 403 | `You can't turn off authentication because there are existing users. If you want to disable WEBUI_AUTH, make sure your web interface doesn't have any existing users and is a fresh installation.` | `EXISTING_USERS` | Reset or keep auth on | `backend/open_webui/constants.py:68` |
| 403 | `401 Unauthorized` | `UNAUTHORIZED` — the literal 403 body is the string `401 Unauthorized` | Match the string, not just the code | `backend/open_webui/constants.py:70` |
| 403 | `You do not have permission to access this resource. Please contact your administrator for assistance.` | `ACCESS_PROHIBITED` | Fix permissions | `backend/open_webui/constants.py:71-73` |
| 403 | `The requested action has been restricted as a security measure.` | `ACTION_PROHIBITED` | Do not retry | `backend/open_webui/constants.py:74` |
| 400 | `FILE_NOT_SENT` | `FILE_NOT_SENT` — the message *is* the literal sentinel `FILE_NOT_SENT` | Match the sentinel | `backend/open_webui/constants.py:76` |
| 400 | `Oops! It seems like the file format you're trying to upload is not supported. Please upload a file with a supported format and try again.` | `FILE_NOT_SUPPORTED` | Change the file | `backend/open_webui/constants.py:77` |
| 404 | `We could not find what you're looking for :/` | `NOT_FOUND` / `USER_NOT_FOUND` | Fix the id | `backend/open_webui/constants.py:79-80` |
| 403 | `Oops! It looks like there's a hiccup. The API key is missing. Please make sure to provide a valid API key to access this feature.` | `API_KEY_NOT_FOUND` | Supply a key | `backend/open_webui/constants.py:81` |
| 403 | `Use of API key is not enabled in the environment.` | `API_KEY_NOT_ALLOWED` | Enable keys | `backend/open_webui/constants.py:82` |
| 403 | `Unusual activities detected, please try again in a few minutes.` | `MALICIOUS` | Back off | `backend/open_webui/constants.py:84` |
| 400 | `Invalid format. Please use the correct format<err>` | `INCORRECT_FORMAT` (templated) | Fix the payload | `backend/open_webui/constants.py:86` |
| 429 | `API rate limit exceeded` | `RATE_LIMIT_EXCEEDED` | Back off | `backend/open_webui/constants.py:87` |
| 404 | `Model '<name>' was not found` | `MODEL_NOT_FOUND` (templated) | Change the model | `backend/open_webui/constants.py:89` |
| 404 | `OpenAI API was not found` | `OPENAI_NOT_FOUND` (takes a name and ignores it) | Check the OpenAI connection | `backend/open_webui/constants.py:90` |
| 503 | `WebUI could not connect to Ollama` | `OLLAMA_NOT_FOUND` | Check Ollama | `backend/open_webui/constants.py:91` |
| 500 | `Oops! Something went wrong while creating your API key. Please try again later. If the issue persists, contact support for assistance.` | `CREATE_API_KEY_ERROR` | Retry later | `backend/open_webui/constants.py:92` |
| 403 | `API key creation is not allowed in the environment.` | `API_KEY_CREATION_NOT_ALLOWED` | Enable creation | `backend/open_webui/constants.py:93` |
| 400 | `The content provided is empty. Please ensure that there is text or data present before proceeding.` | `EMPTY_CONTENT` | Provide content | `backend/open_webui/constants.py:95` |
| 400 | `This feature is only available with SQLite databases.` | `DB_NOT_SQLITE` | Use SQLite for this feature | `backend/open_webui/constants.py:97` |
| 400 | `The URL you provided is invalid. Please double-check and try again.` | `INVALID_URL` | Fix the URL | `backend/open_webui/constants.py:99` |
| 502 | `The server answered with a compressed response, which is not accepted.` | `COMPRESSED_RESPONSE` | Disable upstream compression | `backend/open_webui/constants.py:101` |
| 500 | `Something went wrong while searching the web.` | `WEB_SEARCH_ERROR` | Retry / change search provider | `backend/open_webui/constants.py:103` |
| 403 | `The Ollama API is disabled. Please enable it to use this feature.` | `OLLAMA_API_DISABLED` | Enable it | `backend/open_webui/constants.py:105` |
| 400 | `Oops! The file you're trying to upload is too large. Please upload a file that is less than <size>.` | `FILE_TOO_LARGE` (templated) | Shrink the file | `backend/open_webui/constants.py:107-109` |
| 400 | `Duplicate content detected. Please provide unique content to proceed.` | `DUPLICATE_CONTENT` | Change content | `backend/open_webui/constants.py:111` |
| 400 | `Extracted content is not available for this file. Please ensure that the file is processed before proceeding.` | `FILE_NOT_PROCESSED` | Process the file first | `backend/open_webui/constants.py:112-114` |
| 400 | `The password does not meet the required validation criteria.` | `INVALID_PASSWORD` with no error text | Strengthen the password | `backend/open_webui/constants.py:116` |
| 400 | `Automation limit reached (<size>)` | `AUTOMATION_LIMIT_EXCEEDED` | Raise the limit | `backend/open_webui/constants.py:118` |
| 400 | `Schedule too frequent. Minimum interval is <interval> seconds.` | `AUTOMATION_TOO_FREQUENT` | Slow down | `backend/open_webui/constants.py:119` |
| 400 | `Invalid RRULE: <err>` | `AUTOMATION_INVALID_RRULE` | Fix the RRULE | `backend/open_webui/constants.py:120` |
| 400 | `RRULE has no future occurrences` | `AUTOMATION_NO_FUTURE_RUNS` | Fix the RRULE | `backend/open_webui/constants.py:121` |
| 400 | `RRULE with COUNT requires an explicit DTSTART line to anchor the occurrence window` | `AUTOMATION_COUNT_REQUIRES_DTSTART` | Add DTSTART | `backend/open_webui/constants.py:122-124` |
| 400 | `Recurring events cannot repeat more often than daily` | `CALENDAR_RRULE_TOO_FREQUENT` | Slow down | `backend/open_webui/constants.py:125` |
| 400 | `<name> is disabled` | `FEATURE_DISABLED` | Enable the feature | `backend/open_webui/constants.py:127` |
| 400 | `Input prompt exceeds maximum length of <size>` | `INPUT_TOO_LONG` | Shorten the prompt | `backend/open_webui/constants.py:128` |
| 500 | `The connection to the model closed before the reply finished.` | `MODEL_CONNECTION_CLOSED` | Retry the completion | `backend/open_webui/constants.py:129` |
| 502 | `Open WebUI: Server Connection Error` | `SERVER_CONNECTION_ERROR`. The source carries a comment block: "LICENSE covers this Open WebUI error identifier. Do not alter, remove, obscure, or replace it except as LICENSE permits: https://docs.openwebui.com/license" | Retry or fix the model server | `backend/open_webui/constants.py:130-133` |
| 400 | `Required field <name> is empty` | `REQUIRED_FIELD_EMPTY` | Fill the field | `backend/open_webui/constants.py:134` |
| 400 | `Provider '<name>' is not configured` | `OAUTH_NOT_CONFIGURED` | Configure the provider | `backend/open_webui/constants.py:135` |

## Not established

- Verbatim user-facing strings produced by the React frontend (the `src/` tree was not
  checked out; only `backend/open_webui` was materialised).
- The literal text of the remaining `main.py`/`utils/middleware.py` HTTPException `detail`
  strings: only the ones reached during this pass were transcribed; a full census of all
  `detail=` arguments was not run.
- Task-name/prompt strings in `TASKS` (`title_generation`, `follow_up_generation`,
  `tags_generation`, `emoji_generation`, `query_generation`, `image_prompt_generation`,
  `autocomplete_generation`, `function_calling`, `moa_response_generation`, default
  `generation`) are internal task identifiers, listed here for completeness at
  `backend/open_webui/constants.py:138-152`.