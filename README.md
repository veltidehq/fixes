# Fixes

Turns production errors, metric alerts and GitHub issues into a diagnosis and, where your rules permit it, a pull request that shows its proof.

- **Proof first.** Fixes tries to reproduce the bug before it fixes it. Every pull request says whether the fix is verified, what was checked and how confident Fixes is.
- **Your rules.** You decide when Fixes opens a pull request, opens a draft, waits for approval or gives a diagnosis only. You can turn reproduction off.
- **Runs anywhere.** Fixes needs a place to run code, such as Docker or Kubernetes, only for reproduction.
- **Every source is a plugin.** Planned for version 1: GitHub issues, Sentry, GlitchTip, Prometheus Alertmanager, Grafana and Datadog.
- **Free.** All of self-hosted Fixes uses Apache 2.0, including SSO, roles and audit export.

Fixes removes the cause permanently. Incidents handles the live response and hands over the cause.

**Later:** service-desk tickets, and removal of dead code and stale feature flags.

Status: early development. People can sign in with their company account and see the pages, but Fixes does no work yet. In Settings, Personal you can change the theme. In Settings, Access an Admin sees who uses Fixes and can make another person Admin. In Settings, Audit record an Admin sees who changed what. In Settings, GitHub an Admin registers a GitHub App and tests it. In Settings, Model an Admin connects a model and tests it. In Projects an Admin adds a repository as a Project, tests its connection, sets its limits and gives people a role in it. Home shows which of these steps are still open. Fixes does not use them for work yet. You can run Fixes with Compose or, with the Helm chart, on Kubernetes.

## Start Fixes

To install Fixes on Kubernetes, read [Fixes on Kubernetes](deploy/helm/README.md). This part is for one machine.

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
| `DATABASE_URL` | Address of PostgreSQL 18, for example `postgres://fixes@localhost/fixes`. The database needs the encoding `UTF8` | none, required |
| `PGPASSWORD` | Database password, when it is not in `DATABASE_URL` | none |
| `FIXES_LISTEN` | IP address and port of the server | `127.0.0.1:8080` |
| `FIXES_WEB_DIR` | Folder of the built interface | `web/build` |
| `FIXES_METRICS_LISTEN` | IP address and port for the [counts for Prometheus](deploy/helm/README.md#read-the-counts-with-prometheus), only at `/metrics`. This port has no sign-in, so do not publish it | none, and then no such port |
| `FIXES_ENCRYPTION_KEY` or `FIXES_ENCRYPTION_KEY_FILE` | See [The encryption key](#the-encryption-key) | none, one of them is required |
| `FIXES_URL` and the four sign-in settings | See [Set up sign-in](#set-up-sign-in) | |
| `RUST_LOG` | Log level. `debug` and `trace` also show the logs of the libraries, which can contain private data | `info` |

The program has two commands, which the Helm chart uses with two database users. Without a command, it does the work of both with one user, as in the Compose file.

| Command | What it does |
| --- | --- |
| `fixes-server migrate` | Changes the database to this version, gives the user of the server its rights, and ends. It reads only `DATABASE_URL`, with the owner of the tables, and `FIXES_SERVER_DATABASE_URL`, from which it takes only the name of the user of the server |
| `fixes-server serve` | Runs the server and never changes the tables. It stops when `migrate` of the same version did not run, or when its user can change the audit record |

### The encryption key

Fixes encrypts each credential that an Admin saves, for example the key of the model or the private key of the GitHub App, before it goes to the database. The encryption key is 32 random bytes in base64. `openssl rand -base64 32` makes one. Give it to Fixes in one of two ways:

- `FIXES_ENCRYPTION_KEY` has the key itself. The Compose file uses this one.
- `FIXES_ENCRYPTION_KEY_FILE` has the path of a file with the key, for example a secret of Kubernetes.

Without a key, with both settings, or with a key that is not usable, the server stops and its log names the setting.

- **Keep the key apart from the database** and from its backups. A person who has both can read the credentials.
- **Without this key,** Fixes cannot open the saved credentials. After you lose or change it, Settings, Model and Settings, GitHub say so. Enter the key of the model there again, and [connect a new GitHub App](#connect-github).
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
- **Everybody else** who can sign in at the provider gets an account without a role, and sees no Project until an Admin [gives a role in one](#give-people-a-role-in-a-project). If anybody can make an account at your provider, for example at a public one, permit only your own people in the settings of the provider.
- **One address.** Fixes works only at `FIXES_URL`. `localhost` is not `127.0.0.1`: at the wrong one of the two, the sign-in fails.
- **Safari needs HTTPS,** also on your own machine. At an `http://` address it refuses the cookies of Fixes, and each sign-in fails as expired. Chrome works without HTTPS on your own machine. Firefox is not tested.
- **A session** ends 12 hours after the sign-in. An account that you close at the provider can use Fixes until then, also after a change of provider. Sign out ends only the session of Fixes, not the one at the provider. To end all sessions now, see [the last part](#when-the-only-admin-has-left-or-the-provider-changes).

### Make another person Admin

The person signs in one time. Then an Admin opens Settings, Access and uses Make Admin on the row of that person. Remove Admin takes the role away. The change applies to the next request of the person and ends no session.

- An Admin can do everything in Fixes. Names and email addresses come from your identity provider, and Fixes does not prove them. Check them before you confirm.
- One Admin who can sign in must stay, so Fixes refuses to remove the last one. An Admin of an earlier provider does not count here.
- Have two Admins. Then you do not need the database when one of them leaves.

### Connect GitHub

Fixes works with GitHub as a GitHub App of your company, and not with a token of a person. An Admin of Fixes registers this App from Settings, GitHub.

1. Sign in to GitHub as a person who may register an App: for an organisation, one of its owners or a person who may manage its GitHub Apps.
2. In Settings, GitHub enter the address: `https://github.com`, or the address of your GitHub Enterprise Server without a path. Enter the organisation that will own the App. Without one, the App belongs to your own GitHub account.
3. Continue opens a page of Fixes, which sends GitHub a form that is already filled in. Read the form and confirm it at GitHub. You can change the name there, for example when another App has it.
4. GitHub sends you back, and Fixes saves the App. Do the steps from Continue to here in one hour, in the same browser and with the same account of Fixes.
5. Install the App with the link in the panel, and choose the repositories that Fixes may reach. Then use Test again: the panel lists these repositories.

The App asks for these rights. Each token that Fixes uses for work is for one repository and has only the rights of its task.

| Right | Reason |
| --- | --- |
| Metadata: read | To see which repositories the App can reach |
| Contents: write | To read the code, and to push a fix to a branch of its own |
| Issues: write | To read issues and to comment on them |
| Pull requests: write | To open Fix PRs and to follow them |

Fixes does not ask for the right to change workflows, so GitHub refuses a push of Fixes that changes a file in `.github/workflows`.

- **One account.** The App is private: only the account that owns it can install it. So one install of Fixes works with one organisation, or with one person.
- **GitHub must reach Fixes.** GitHub sends events to `<FIXES_URL>/webhooks/github`. It can refuse the form when `FIXES_URL` is an address of your own machine. This version of Fixes does not answer these events yet, so GitHub shows failed deliveries in the settings of the App.
- **Addresses.** An address must start with `https://`; `http://` works only for the machine on which the server runs. An IPv6 address or a server name with `_` does not work: use another name of the server. Fixes does not work with GitHub Enterprise Cloud at `*.ghe.com`. It calls only `https://api.github.com`, or `/api/v3` of your own server.
- **The credentials.** Fixes saves the private key and the webhook secret encrypted, and nobody can read them again. It throws the client secret away.
- **After a new encryption key,** Fixes cannot open the private key, and the panel shows the fields again. Register a new App, install it, and then delete the old one at GitHub.
- **To replace an App that still works,** for example with one of another organisation, delete it at GitHub first. Test again then says that GitHub refuses the key or does not know the App, and the panel shows the fields for a new App. If nobody deleted the App, check the clock of the server first, because GitHub also refuses a key when the time is wrong.
- **After a change of `FIXES_URL`,** open the settings of the App at GitHub and put the new address into the homepage, the setup and the webhook address. Fixes cannot change them.
- **When Fixes could not save a new App,** the page says so. A stop of Fixes during the last step can have the same effect. Delete this App at GitHub and start again, because GitHub gives the private key only one time.
- **A proxy or a certificate of your company:** see [the part about them](#a-company-certificate-or-an-outgoing-proxy).

### Connect a model

In Settings, Model an Admin enters the address, the model name and the key of a model endpoint. Fixes needs an endpoint with the Chat Completions API of OpenAI and a model that can call tools. Later versions send code of your company to this address, so choose an endpoint that may have it.

- **Address** is the part before `/chat/completions`, for example `https://models.example.com/v1`. It must start with `https://`. `http://` works only for the machine on which the server runs, and in a container that is the container itself. So a model server beside Fixes needs HTTPS in front of it.
- **Model name** is the exact name that the endpoint knows.
- **Key** goes to the endpoint as `Authorization: Bearer <key>`. If your endpoint needs no key, enter any text.
- **Test** sends one request with a fixed text and one tool, with the values in the fields. You can test before you save. A failure shows its reason and the HTTP status. Fixes does not show the text of the endpoint, because it can repeat the key.

Nobody can read a saved key again. The panel says who saved it and when. The key belongs to the complete address with which it was saved: when you change the address, also only its path, enter the key again. Fixes follows no redirect. To connect through a proxy of your company or with its certificate, see [the part about them](#a-company-certificate-or-an-outgoing-proxy).

### Add a Project

A Project is a repository that Fixes works for. [Connect GitHub](#connect-github) first, and let the App reach the repository. Then an Admin opens Projects, Add Project and enters a name and the repository as `owner/name`. Then [give your team a role](#give-people-a-role-in-a-project), because only an Admin sees a Project without one.

- **Fixes looks for the repository first.** If the App does not reach it, or if GitHub fails, the form shows the reason and Fixes saves nothing.
- **One repository has one Project.** Two Projects can have the same name.
- **A new name or a move at GitHub** changes nothing for the Project. Fixes finds the repository again by its ID at GitHub, and the next connection test shows the new name. After a move, the App must reach the repository at its new owner. A Project belongs to its GitHub server: after you connect an App of another server, it says that the App does not reach the repository.
- **The connection test** runs when the Overview of the Project opens, and with Test again. The list of the Projects says when GitHub worked or failed the last time.
- **The limits** are the number of Runs at one time (1 to 100) and the minutes for each Run (1 to 1,440). Fixes has no default for them, and no Run starts until somebody saves both. New limits apply to Runs that start later. This version of Fixes starts no Runs yet.

This version cannot rename or remove a Project, or give it another repository.

### Give people a role in a Project

The person signs in one time, because Fixes knows nobody else. Then an Admin opens the Project, People, looks for the name or the email address, and gives the role. The change applies to the next request of the person. After the loss of the role, a visible page of the Project closes by itself in about 30 seconds, when Fixes answers. A page in the background closes when the person opens it again.

| What | Admin | Maintainer | Viewer |
| --- | --- | --- | --- |
| See the Project, its connection, its limits and its people | each Project | yes | yes |
| Test the connection and save the limits | each Project | yes | no |
| Give, change and take roles, and name Approvers | each Project | no | no |
| Add a Project, and open the settings of the install | yes | no | no |

- **Without a role,** a person sees nothing of a Project. Its address gives the same answer as one that does not exist.
- **Each person with a role in a Project** sees the names and the email addresses of the others there.
- **An Admin** needs no role in a Project. An Admin who has one keeps it after the loss of the role Admin.
- **The Approvers** are the people who will approve what Fixes does in this Project. This version of Fixes asks for no approval yet. Without a named Approver, each Maintainer is one. As soon as one person is named, exactly the named people are the Approvers.
- **The first name** also names each Maintainer of that moment, so that nobody loses the right. A person who becomes Maintainer later needs a name.
- **A name goes away** with the role, and when a Maintainer becomes a Viewer. After the last name, the Maintainers are the Approvers again, also one whose name an Admin removed earlier.
- **An Admin without a role** in the Project is no Approver.

### See who changed what

In Settings, Audit record an Admin sees each change of a role and of an Approver: who made it, whom it changed, and when. A change in a Project also names the Project. A change of the model settings, a new GitHub App and each new credential have an entry too, without a changed person and without the values. A new Project and each change of its limits have an entry with the name that the Project had then. The first Admin has an entry too, from the sign-in that gave the role. Fixes saves a change and its entry together, or neither of them.

- **The filter** has the person who made the change, the Project, the action, and the first and the last day. Days and times are in the time zone of your browser.
- **Export** saves the entries that match as `fixes-audit-record.csv`, with times in UTC. A file has at most 50,000 entries. If more match, there is no file: choose a shorter time.
- **In the file,** the cells are in quotes, with commas between them. A name or an address that starts with `=`, `+`, `-`, `@`, their full-width forms, a tab or a line break has a `'` before it, so that a spreadsheet does not run it as a formula. This is also so when spaces or quotes come first. A `'` is also after each `;`, tab or line break inside a name when such a sign follows. `person_id` and `subject_id` are values of `id` in `access.people`, which also has the subject of each person at the provider. For a change of a Project, the subject is the Project. For a change of the install, the `subject` cells are empty.
- **The last four columns** are new in this version, after the nine that the file had before: `run_id`, `subject_kind` (`person` or `project`), `project_id` and `project_name`. A later version of Fixes also writes entries for what a Run does. Such an entry has a `run_id`, and its `person` cells are empty.
- **Where Excel uses `;` between cells,** do not open the file directly. Excel does not split the rows at the commas there, and it can split a name at a `;`. The `'` after a `;` is for this case, but nobody tested it in Excel. Import the file with Data, From Text/CSV.

The record has limits:

- A change in the configuration of the install, or directly in the database, has no entry. This is also so for the commands at the end of this section. An Admin from before an upgrade to this version has no entry for that role.
- The database refuses to change or delete an entry. But the owner of the tables and a superuser of PostgreSQL can go around this protection, and the table does not show it afterwards. On Kubernetes, the server has a user of its own that cannot do this. In an install with one database user, for example with Compose, the server itself is that owner. In both, keep exported files in another place if you must prove that nobody changed the record.
- Entries keep names and email addresses, and they have no end date. Fixes cannot delete them, also when a person leaves.

### Let other people open Fixes

The port is open only on your own machine. Put a proxy with HTTPS in front of it, and set `FIXES_URL` to the address of the proxy. The proxy must send all paths to Fixes and must not change the header `Origin`. It must wait at least 50 seconds for an answer, because a test of the model can take that long. An add or a test of a Project can take 40 seconds. If it keeps connections to Fixes open without a request, it must close them in less than 75 seconds, because Fixes closes them then. Fixes calls your provider at each request to `/sign-in`, so let the proxy limit how often one client opens the addresses below `/sign-in`.

### A company certificate or an outgoing proxy

Fixes calls the provider, GitHub and the model endpoint directly. If that needs a proxy or the certificate authority of your company, add a second Compose file, and start with `-f deploy/compose.yaml -f <your file>`:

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

On Kubernetes, the chart has [values for both](deploy/helm/README.md#a-company-certificate-or-an-outgoing-proxy).

### When the only Admin has left, or the provider changes

If another Admin can still sign in, use [Settings, Access](#make-another-person-admin). The rest of this part is for an install in which no Admin can sign in.

A person belongs to one provider, so for `FIXES_FIRST_ADMIN` an Admin of an earlier provider still counts. Take the role away in the database. This command takes it from every Admin. Then name another person in `FIXES_FIRST_ADMIN`, start Fixes again, and let that person sign in.

```sh
docker compose -f deploy/compose.yaml exec db psql --username=fixes --command="UPDATE access.people SET is_admin = false"
```

After a change of the provider, each person gets a new account at the first sign-in. The roles in Projects stay with the old accounts, so [give them again](#give-people-a-role-in-a-project), and take them from the old accounts.

The sessions continue for up to 12 hours. This command ends all of them now, and each person must sign in again:

```sh
docker compose -f deploy/compose.yaml exec db psql --username=fixes --command="DELETE FROM access.sessions"
```

On Kubernetes, run the two SQL statements in `psql` as `fixes_owner`. Then change `signIn.firstAdmin` in your values and run `helm upgrade`.

## Back up and restore

Back up two things, and keep them in two places. A person who has both can read the credentials in the database.

| What | How often | Without it |
| --- | --- | --- |
| The database | Each day, and before each upgrade | People, settings and the audit record are lost |
| The [encryption key](#the-encryption-key) | One time, when you make it, in your password store | The rest works, but Fixes asks for the key of the model again, and needs a new [GitHub App](#connect-github) |

Use `pg_dump` and `pg_restore` of the same PostgreSQL version as the server, or a later one. Give each backup a name of its own, as below, so that a backup that fails does not replace the last good one. A backup has names, email addresses and the audit record. If other people use the same machine, run `umask 077` first, so that only you can read the file. Try a restore before you need one. After a restore, the changes since the backup are lost, also the entries of the audit record.

A restore also brings back the Admins, the roles in Projects, the Approvers and the sessions of that time, for example of a person who is no longer Admin. So the steps below delete the sessions. When Fixes works again, look at the Admins in Settings, Access and at the tab People of each Project.

### Back up with Compose

```sh
docker compose -f deploy/compose.yaml exec -T db pg_dump --username=fixes --format=custom fixes > "fixes-$(date +%F-%H%M%S).dump"
```

The encryption key is `FIXES_ENCRYPTION_KEY` in `deploy/.env`. Copy it to your password store, not beside the backup.

### Restore with Compose

Use the version of Fixes that made the backup, or a later one. `FIXES_ENCRYPTION_KEY` must have the key from the time of the backup. On a new machine, start only the database first, with `docker compose -f deploy/compose.yaml up --detach --wait db`. Run one command after the other, and stop at the first one that fails:

```sh
docker compose -f deploy/compose.yaml stop server
docker compose -f deploy/compose.yaml exec db psql --username=fixes --dbname=postgres --command="ALTER DATABASE fixes RENAME TO fixes_before_restore"
docker compose -f deploy/compose.yaml exec db createdb --username=fixes --maintenance-db=postgres fixes
docker compose -f deploy/compose.yaml exec -T db pg_restore --username=fixes --dbname=fixes --exit-on-error --single-transaction < fixes-2026-12-25-083000.dump
docker compose -f deploy/compose.yaml exec db psql --username=fixes --dbname=fixes --command="DELETE FROM access.sessions"
```

When all of them passed, start Fixes:

```sh
docker compose -f deploy/compose.yaml up --detach --build
```

If `pg_restore` or the command after it failed, do not start Fixes. After a failed `pg_restore`, it would start as a new install in the empty database. To go back to the old data, remove the new database and give the old one its name again:

```sh
docker compose -f deploy/compose.yaml exec db dropdb --username=fixes --maintenance-db=postgres fixes
docker compose -f deploy/compose.yaml exec db psql --username=fixes --dbname=postgres --command="ALTER DATABASE fixes_before_restore RENAME TO fixes"
```

The old data stays in the database `fixes_before_restore`. When Fixes works again, remove it:

```sh
docker compose -f deploy/compose.yaml exec db dropdb --username=fixes --maintenance-db=postgres fixes_before_restore
```

### Back up on Kubernetes

Run this as the owner, on a machine that can reach PostgreSQL. It asks for the password. `sslrootcert=system` accepts the usual public certificate authorities. For an authority of your company, write the path of its file there. Never copy `sslrootcert=system` into a Secret of the chart: Fixes does not know this value, and cannot connect with it. A managed PostgreSQL can also make its own backups.

```sh
pg_dump --format=custom --file="fixes-$(date +%F-%H%M%S).dump" "postgres://fixes_owner@postgres.example.com/fixes?sslmode=verify-full&sslrootcert=system"
```

The Secrets of the chart are not in this file. Keep the encryption key and the two database addresses in your password store.

### Restore on Kubernetes

Restore into a new database, so that the old one stays until you know that the new one is good. On a new PostgreSQL server, first [make the two users](deploy/helm/README.md#1-make-two-database-users) with the same names.

1. As an administrator of PostgreSQL, make the database:

   ```sql
   GRANT fixes_owner TO CURRENT_USER;
   CREATE DATABASE fixes_restored OWNER fixes_owner ENCODING 'UTF8' TEMPLATE template0;
   ```

2. As the owner, restore the backup:

   ```sh
   pg_restore --exit-on-error --single-transaction --dbname="postgres://fixes_owner@postgres.example.com/fixes_restored?sslmode=verify-full&sslrootcert=system" fixes-2026-12-25-083000.dump
   ```

   For a backup from Compose, add `--no-owner --no-privileges`, because its tables belong to the user `fixes`.

   Then delete the sessions of that time:

   ```sh
   psql --command="DELETE FROM access.sessions" "postgres://fixes_owner@postgres.example.com/fixes_restored?sslmode=verify-full&sslrootcert=system"
   ```

3. Make a Secret `fixes-database-restored` with both addresses, [as at the install](deploy/helm/README.md#2-make-the-secrets), with `fixes_restored` as the database. If the Secret of the encryption key is lost too, make it again with the old key.
4. In your values, change `database.owner.secret` and `database.server.secret` to `fixes-database-restored`. To go back to an earlier version, also change `image`, and use the chart of that version. Then run:

   ```sh
   helm upgrade fixes deploy/helm --namespace fixes --values values.yaml --wait --timeout 10m
   ```

5. Change the name of the database in your backup command to `fixes_restored`. Never use `helm rollback` to a revision from before the restore, because that one names the Secret of the old database. When Fixes works again, remove the old database as an administrator, with `DROP DATABASE fixes;`.
