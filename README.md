# Fixes

Turns production errors, metric alerts and GitHub issues into a diagnosis and, where your rules permit it, a pull request that shows its proof.

- **Proof first.** Fixes tries to reproduce the bug before it fixes it. Every pull request says whether the fix is verified, what was checked and how confident Fixes is.
- **Your rules.** You decide when Fixes opens a pull request, opens a draft, waits for approval or gives a diagnosis only. You can turn reproduction off.
- **Runs anywhere.** Fixes needs a place to run code, such as Docker or Kubernetes, only for reproduction.
- **Every source is a plugin.** Planned for version 1: GitHub issues, Sentry, GlitchTip, Prometheus Alertmanager, Grafana and Datadog.
- **Free.** All of self-hosted Fixes uses Apache 2.0, including SSO, roles and audit export.

Fixes removes the cause permanently. Incidents handles the live response and hands over the cause.

**Later:** service-desk tickets, and removal of dead code and stale feature flags.

Status: early development. People can sign in with their company account and see the pages, but Fixes does no work yet. In Settings, Personal you can change the theme. In Settings, Access an Admin sees who uses Fixes and can make another person Admin. In Settings, Audit record an Admin sees who changed what. In Settings, Model an Admin connects a model and tests it, but Fixes does not use it for work yet.

## Start Fixes

You need a container engine with Compose, for example Docker. From a checkout of this repository, first make the [encryption key](#the-encryption-key), one time:

```sh
printf '\nFIXES_ENCRYPTION_KEY=%s\n' "$(openssl rand -base64 32)" >> deploy/.env
```

Then start Fixes:

```sh
docker compose -f deploy/compose.yaml up --build
```

The first build takes several minutes. Then open <http://127.0.0.1:8080>. Only your own machine can open this address. The page says that sign-in is not set up: nobody can use Fixes before you [set it up](#set-up-sign-in).

- Without `FIXES_ENCRYPTION_KEY`, each Compose command stops with a message, also `down` and `logs`.
- The database password is `FIXES_DATABASE_PASSWORD`, with the default `fixes`. Set it before the first start: PostgreSQL keeps the first password. The port of the database is not published.
- `GET /healthz` answers when the server runs. `GET /readyz` answers 200 only when the database answers too.
- When the database is not available at the start, the server stops, its log names the cause, and the container engine starts it again.

To run the server without a container, build the interface (`npm ci && npm run build` in `web/`) and start `cargo run --locked` with these settings:

| Setting | Meaning | Default |
| --- | --- | --- |
| `DATABASE_URL` | Address of PostgreSQL 18, for example `postgres://fixes@localhost/fixes` | none, required |
| `PGPASSWORD` | Database password, when it is not in `DATABASE_URL` | none |
| `FIXES_LISTEN` | IP address and port of the server | `127.0.0.1:8080` |
| `FIXES_WEB_DIR` | Folder of the built interface | `web/build` |
| `FIXES_ENCRYPTION_KEY` or `FIXES_ENCRYPTION_KEY_FILE` | See [The encryption key](#the-encryption-key) | none, one of them is required |
| `FIXES_URL` and the four sign-in settings | See [Set up sign-in](#set-up-sign-in) | |
| `RUST_LOG` | Log level. `debug` and `trace` also show the logs of the libraries, which can contain private data | `info` |

### The encryption key

Fixes encrypts each credential that an Admin saves, for example the key of the model, before it goes to the database. The encryption key is 32 random bytes in base64. `openssl rand -base64 32` makes one. Give it to Fixes in one of two ways:

- `FIXES_ENCRYPTION_KEY` has the key itself. The Compose file uses this one.
- `FIXES_ENCRYPTION_KEY_FILE` has the path of a file with the key, for example a secret of Kubernetes.

Without a key, with both settings, or with a key that is not usable, the server stops and its log names the setting.

- **Keep the key apart from the database** and from its backups. A person who has both can read the credentials.
- **Without this key,** Fixes cannot open the saved credentials. After you lose or change it, enter the key of the model again in Settings, Model.
- **An upgrade** from a version without this setting needs it before the first start.

## Set up sign-in

People sign in at the identity provider of your company, with OpenID Connect. Fixes has no passwords of its own.

1. Add Fixes to your identity provider as a web application (a confidential client with the authorization code flow and the scopes `openid`, `email` and `profile`). Its redirect address is `<FIXES_URL>/sign-in/callback`, for example `https://fixes.example.com/sign-in/callback`.
2. Give Fixes these settings, for example in the file `deploy/.env`, and start it again:

| Setting | Meaning | Default |
| --- | --- | --- |
| `FIXES_URL` | The address at which people open Fixes, without a path. It must start with `https://`, except on your own machine | `http://127.0.0.1:8080` |
| `FIXES_OIDC_ISSUER` | Issuer address of the provider, exactly as its `/.well-known/openid-configuration` names it | none |
| `FIXES_OIDC_CLIENT_ID` | Client ID of Fixes at the provider | none |
| `FIXES_OIDC_CLIENT_SECRET` | Client secret of Fixes at the provider | none |
| `FIXES_FIRST_ADMIN` | Email address of the first Admin, or the subject (`sub`) that the provider gives this person | none |

Set all four sign-in settings or none of them. With only some, the server stops and its log names the missing one.

- **The first Admin** becomes Admin at a sign-in while Fixes has no Admin. While an Admin exists, the setting gives nothing. An email address works only when the provider sends `email_verified: true`. If it does not, the person gets no role, and the log says that the provider did not verify the address. Then use the subject. Fixes reads each value with an `@` as an email address.
- **The subject** of a person is in the database after the first sign-in of that person. Read it with `SELECT subject, name, email FROM access.people` in the `psql` command at the end of this section.
- **The ID token** must have the claims `name`, `email` and `email_verified`. Fixes does not ask the UserInfo address of the provider. Without these claims, Fixes shows the subject as the name, and an email address in `FIXES_FIRST_ADMIN` matches nobody.
- **Everybody else** who can sign in at the provider gets an account without a role, and sees no Project. If anybody can make an account at your provider, for example at a public one, permit only your own people in the settings of the provider.
- **One address.** Fixes works only at `FIXES_URL`. `localhost` is not `127.0.0.1`: at the wrong one of the two, the sign-in fails.
- **Safari needs HTTPS,** also on your own machine. At an `http://` address it refuses the cookies of Fixes, and each sign-in fails as expired. Chrome works without HTTPS on your own machine. Firefox is not tested.
- **A session** ends 12 hours after the sign-in. An account that you close at the provider can use Fixes until then, also after a change of provider. Sign out ends only the session of Fixes, not the one at the provider. To end all sessions now, see [the last part](#when-the-only-admin-has-left-or-the-provider-changes).

### Make another person Admin

The person signs in one time. Then an Admin opens Settings, Access and uses Make Admin on the row of that person. Remove Admin takes the role away. The change applies to the next request of the person and ends no session.

- An Admin can do everything in Fixes. Names and email addresses come from your identity provider, and Fixes does not prove them. Check them before you confirm.
- One Admin who can sign in must stay, so Fixes refuses to remove the last one. An Admin of an earlier provider does not count here.
- Have two Admins. Then you do not need the database when one of them leaves.

### Connect a model

In Settings, Model an Admin enters the address, the model name and the key of a model endpoint. Fixes needs an endpoint with the Chat Completions API of OpenAI and a model that can call tools. Later versions send code of your company to this address, so choose an endpoint that may have it.

- **Address** is the part before `/chat/completions`, for example `https://models.example.com/v1`. It must start with `https://`. `http://` works only for the machine on which the server runs, and in a container that is the container itself. So a model server beside Fixes needs HTTPS in front of it.
- **Model name** is the exact name that the endpoint knows.
- **Key** goes to the endpoint as `Authorization: Bearer <key>`. If your endpoint needs no key, enter any text.
- **Test** sends one request with a fixed text and one tool, with the values in the fields. You can test before you save. A failure shows its reason and the HTTP status. Fixes does not show the text of the endpoint, because it can repeat the key.

Nobody can read a saved key again. The panel says who saved it and when. The key belongs to the complete address with which it was saved: when you change the address, also only its path, enter the key again. Fixes follows no redirect. To connect through a proxy of your company or with its certificate, see [the part about them](#a-company-certificate-or-an-outgoing-proxy).

### See who changed what

In Settings, Audit record an Admin sees each change of a role: who made it, whom it changed, and when. A change of the model settings and each new key have an entry too, without a changed person and without the values. The first Admin has an entry too, from the sign-in that gave the role. Fixes saves a change and its entry together, or neither of them.

- **The filter** has the person who made the change, the action, and the first and the last day. Days and times are in the time zone of your browser.
- **Export** saves the entries that match as `fixes-audit-record.csv`, with times in UTC. A file has at most 50,000 entries. If more match, there is no file: choose a shorter time.
- **In the file,** the cells are in quotes, with commas between them. A name or an address that starts with `=`, `+`, `-`, `@`, their full-width forms, a tab or a line break has a `'` before it, so that a spreadsheet does not run it as a formula. This is also so when spaces or quotes come first. A `'` is also after each `;`, tab or line break inside a name when such a sign follows. `person_id` and `subject_id` are values of `id` in `access.people`, which also has the subject of each person at the provider. For a change that is not about a person, the three `subject` cells are empty.
- **Where Excel uses `;` between cells,** do not open the file directly. Excel does not split the rows at the commas there, and it can split a name at a `;`. The `'` after a `;` is for this case, but nobody tested it in Excel. Import the file with Data, From Text/CSV.

The record has limits:

- A change in the configuration of the install, or directly in the database, has no entry. This is also so for the commands at the end of this section. An Admin from before an upgrade to this version has no entry for that role.
- The database refuses to change or delete an entry. But the owner of the database, which is also the database user of Fixes, can go around this protection, and the table does not show it afterwards. Keep exported files in another place if you must prove that nobody did.
- Entries keep names and email addresses, and they have no end date. Fixes cannot delete them, also when a person leaves.

### Let other people open Fixes

The port is open only on your own machine. Put a proxy with HTTPS in front of it, and set `FIXES_URL` to the address of the proxy. The proxy must send all paths to Fixes and must not change the header `Origin`. It must wait at least 50 seconds for an answer, because a test of the model can take that long. Fixes calls your provider at each request to `/sign-in`, so let the proxy limit how often one client opens the addresses below `/sign-in`.

### A company certificate or an outgoing proxy

Fixes calls the provider and the model endpoint directly. If that needs a proxy or the certificate authority of your company, add a second Compose file, and start with `-f deploy/compose.yaml -f <your file>`:

```yaml
services:
  server:
    environment:
      HTTPS_PROXY: http://proxy.example.com:3128
      SSL_CERT_FILE: /certificates.pem
    volumes:
      - ./certificates.pem:/certificates.pem:ro
```

Compose reads `./certificates.pem` from the folder of the first file, which is `deploy/`. Put the file there, or write its full path. The server does not run as root, so everybody must have read permission for the file. The file in `SSL_CERT_FILE` replaces the usual list of certificate authorities. If you also need public ones, put them in the same file.

### When the only Admin has left, or the provider changes

If another Admin can still sign in, use [Settings, Access](#make-another-person-admin). The rest of this part is for an install in which no Admin can sign in.

A person belongs to one provider, so for `FIXES_FIRST_ADMIN` an Admin of an earlier provider still counts. Take the role away in the database. This command takes it from every Admin. Then name another person in `FIXES_FIRST_ADMIN`, start Fixes again, and let that person sign in.

```sh
docker compose -f deploy/compose.yaml exec db psql --username=fixes --command="UPDATE access.people SET is_admin = false"
```

The sessions continue for up to 12 hours. This command ends all of them now, and each person must sign in again:

```sh
docker compose -f deploy/compose.yaml exec db psql --username=fixes --command="DELETE FROM access.sessions"
```
