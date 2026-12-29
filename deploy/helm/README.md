# Fixes on Kubernetes

The chart starts one copy of Fixes. It needs a PostgreSQL that you run yourself, and Kubernetes Secrets that you make. It makes no Secret, no database, no Ingress and no monitoring object.

You need:

- **Kubernetes** with IPv4 addresses for its pods. Fixes does not listen on IPv6 there.
- **Helm 4.** Helm 3 is not tested.
- **PostgreSQL 18** that the cluster can reach.
- **An image.** Fixes publishes none yet, so build it from a checkout of this repository, and push it to a registry that the cluster can read:

  ```sh
  docker build --file deploy/Dockerfile --tag registry.example.com/fixes:0.1.0 .
  docker push registry.example.com/fixes:0.1.0
  ```

  The image is for the processor type of the machine that builds it. If your nodes have another type, add for example `--platform linux/amd64` to `docker build`.

  Give each build a tag of its own, never `latest`: after an upgrade, the tag says which version to go back to.

The commands below use the namespace `fixes` and the release name `fixes`.

## Install

### 1. Make two database users

`fixes_owner` owns the tables and runs the migrations. `fixes_server` runs the server: it can add and read entries of the audit record, and it cannot change or delete them. Run this in `psql` as an administrator of PostgreSQL:

```sql
CREATE ROLE fixes_owner LOGIN;
CREATE ROLE fixes_server LOGIN;
\password fixes_owner
\password fixes_server
GRANT fixes_owner TO CURRENT_USER;
CREATE DATABASE fixes OWNER fixes_owner ENCODING 'UTF8' TEMPLATE template0;
```

An administrator without the superuser right, as in most managed PostgreSQL services, needs the `GRANT` to make a database for another user.

Give `fixes_server` nothing else. Fixes gives it its rights at each install and upgrade. Fixes refuses to start when this user is a superuser or an owner, or can become one through a role. The roles `pg_execute_server_program`, `pg_read_server_files` and `pg_write_server_files` count as such a way.

There are two exceptions, both for a database in which you took rights away from everybody (`PUBLIC`). `serve` then stops, also after a good `migrate`:

- **`permission denied for database`:** run `GRANT CONNECT ON DATABASE fixes TO fixes_server;`
- **`relation "_sqlx_migrations" does not exist`:** `serve` cannot see which migrations ran. Run this in the database `fixes`: `GRANT USAGE ON SCHEMA public TO fixes_server;`

### 2. Make the Secrets

Write each address into a file, so that no password goes to the history of your shell. A sign such as `@`, `/` or `%` in a password needs its [percent form](https://developer.mozilla.org/docs/Glossary/Percent-encoding). If other people use the same machine, run `umask 077` first, so that only you can read the files.

| File | Content |
| --- | --- |
| `owner-url` | `postgres://fixes_owner:<password>@postgres.example.com/fixes?sslmode=verify-full` |
| `server-url` | `postgres://fixes_server:<password>@postgres.example.com/fixes?sslmode=verify-full` |

Keep `sslmode=verify-full`. Without it, Fixes does not check the certificate of PostgreSQL, and also connects without TLS.

Both addresses must name the same database. Fixes does not compare them.

```sh
kubectl create namespace fixes
kubectl create secret generic fixes-database --namespace fixes --from-file=owner-url --from-file=server-url
openssl rand -base64 32 > encryption-key
kubectl create secret generic fixes-encryption --namespace fixes --from-file=encryption-key
```

Put `encryption-key` in your password store, apart from the backups of the database. The [README of Fixes](../../README.md#the-encryption-key) says what this key does.

For the sign-in, write the client secret of your identity provider into a file `client-secret`, and make its Secret in the same way:

```sh
kubectl create secret generic fixes-sign-in --namespace fixes --from-file=client-secret
```

Then delete all these files: `owner-url`, `server-url`, `encryption-key` and `client-secret`.

### 3. Write the values

`values.yaml` in your own repository:

```yaml
image: registry.example.com/fixes:0.1.0
url: https://fixes.example.com
database:
  owner:
    secret: fixes-database
    key: owner-url
  server:
    secret: fixes-database
    key: server-url
encryptionKey:
  secret: fixes-encryption
  key: encryption-key
signIn:
  issuer: https://accounts.example.com
  clientId: fixes
  clientSecret:
    secret: fixes-sign-in
    key: client-secret
  firstAdmin: ada@example.com
```

| Value | Meaning |
| --- | --- |
| `image` | Needed. The whole name of the image |
| `imagePullSecrets` | The Secrets for the registry, for example `[{name: registry-sign-in}]` |
| `database.owner`, `database.server` | Needed. The Secret and the key in it, for each of the two addresses |
| `encryptionKey` | Needed. The Secret and the key in it |
| `url` | The address at which people open Fixes. Without it, only `http://127.0.0.1:8080` works |
| `signIn.issuer`, `signIn.clientId`, `signIn.firstAdmin` | See [Set up sign-in](../../README.md#set-up-sign-in) |
| `signIn.clientSecret` | The Secret and the key in it. Set all four parts of `signIn` or none |
| `certificateAuthorities` | See [A company certificate](#a-company-certificate-or-an-outgoing-proxy) |
| `httpsProxy`, `noProxy` | The outgoing proxy of the server, without a user name or a password |
| `resources` | The requests and limits of both containers |

Helm refuses a needed value that is missing, or a value that it does not know, and names it. Only the server checks that the sign-in is complete: it stops at its start and names the missing part.

### 4. Install

```sh
helm install fixes deploy/helm --namespace fixes --values values.yaml --wait --timeout 10m
```

Helm 4 waits for the server only with `--wait`. To look at Fixes before it has an address, set `url` to `http://127.0.0.1:8080` or leave it out, run this command, and open <http://127.0.0.1:8080>:

```sh
kubectl port-forward --namespace fixes service/fixes 8080:http
```

Then send your Ingress or gateway, with HTTPS, to the port `http` of the Service `fixes`. See [Let other people open Fixes](../../README.md#let-other-people-open-fixes) for what the proxy must do. Never send it to the port `metrics`.

## Upgrade

1. Build and push the image of the new version, and change `image` in your values.
2. [Back up the database](../../README.md#back-up-and-restore) directly before the next step. The way back needs this backup when a migration ran, and it does not have what people did after it.
3. Upgrade, with the chart of the same checkout:

   ```sh
   helm upgrade fixes deploy/helm --namespace fixes --values values.yaml --wait --timeout 10m
   ```

The old version stops first. Then the init container `migrate` changes the database, and the new version starts. Fixes is away during this time.

A migration of much data can take longer than `--timeout`. Helm then reports a failure, but the migration goes on. The same happens after 10 minutes with a longer `--timeout`, because Kubernetes then marks the Deployment as failed. Look at the pod before you do anything else: while `migrate` is `Running`, wait, and do not go back or restart. When Fixes is ready, run the same `helm upgrade` again, so that Helm records a good upgrade.

Do not use `--rollback-on-failure`, or the same option of a deployment tool. It goes back after the timeout, also while `migrate` still runs. If a migration of the new version was applied, the old version then does not start.

**After you change a Secret or the ConfigMap,** the pod keeps the old value until you start it again:

```sh
kubectl rollout restart deployment/fixes --namespace fixes
```

### When a migration fails

The new version does not start, and the old one is already stopped. So Fixes is away until you repair the cause or go back. The end of `migrate` names the migration and the cause:

```sh
kubectl describe pod --namespace fixes --selector app.kubernetes.io/instance=fixes
```

```text
  migrate:
    State:       Waiting
      Reason:    CrashLoopBackOff
    Last State:  Terminated
      Exit Code: 1
      Message:   {"timestamp":"…","level":"ERROR","message":"Fixes stops","cause":"cannot apply the database migrations: while executing migration 5: …"}
```

The failed migration changed nothing. An earlier migration of the same upgrade can be there already. Repair the cause. Kubernetes tries again by itself, with up to 5 minutes between two tries. `kubectl rollout restart deployment/fixes --namespace fixes` tries at once.

### Go back to the version before

Find the last revision that worked, and go back to it. For example, for revision 3:

```sh
helm history fixes --namespace fixes
helm rollback fixes 3 --namespace fixes --wait --timeout 10m
```

Always name the revision. Without it, Helm takes the one before the last, which is a failed one after a second try.

A revision also brings back its values. So after a [restore](../../README.md#restore-on-kubernetes), never go back to a revision from before it: that one names the Secret of the old database.

This is enough only when no migration of the new version ran. If one ran, the old version stops with "migration 5 was previously applied but is missing in the resolved migrations". There is no way to take a migration back. [Restore the backup](../../README.md#restore-on-kubernetes) from before the upgrade. What people did after the backup is lost.

## Read the counts with Prometheus

The Service has the port `metrics` (9464) with the path `/metrics`:

| Count | Labels |
| --- | --- |
| `fixes_http_requests_total` | `method`, `route`, `status`. `route` is the template of the address, for example `/api/v1/people/{person_id}`. A page, a file or an unknown path is `other` |
| `fixes_jobs_total` | `result`: `completed` or `failed`. Fixes has no jobs yet, so both are 0 |
| `fixes_errors_total` | `level`: `error` or `warn`. The errors and warnings in the log of Fixes, also when `RUST_LOG` hides them. An error stops Fixes, and the counts then start again at 0, so watch `warn`, the `status` 5xx and the restarts of the pod |

The counts have no name, address or ID of a person. They start at 0 when the pod starts. The port has no sign-in, and each pod of the cluster can read it. Use a NetworkPolicy if that is too open.

With the Prometheus Operator:

```yaml
apiVersion: monitoring.coreos.com/v1
kind: ServiceMonitor
metadata:
  name: fixes
  namespace: fixes
spec:
  selector:
    matchLabels:
      app.kubernetes.io/instance: fixes
  endpoints:
    - port: metrics
```

Many installs of the operator read only a ServiceMonitor with a label of their own, for example `release: <name>`, and show no error for another one. Look at `serviceMonitorSelector` of your `Prometheus` object, and add its label under `metadata.labels`.

Without it, in the configuration of Prometheus:

```yaml
scrape_configs:
  - job_name: fixes
    static_configs:
      - targets: [fixes.fixes.svc.cluster.local:9464]
```

## A company certificate or an outgoing proxy

If your provider, GitHub Enterprise Server or model endpoint has a certificate of your company, put the certificate authorities in a ConfigMap with the key `ca.pem`:

```sh
kubectl create configmap company-authorities --namespace fixes --from-file=ca.pem
```

Then set `certificateAuthorities: company-authorities`. The file replaces the usual list, so also put the public authorities in it if you need them.

Both containers have the file at `/etc/fixes/ca.pem`. The connection to PostgreSQL does not use it by itself. If the certificate of PostgreSQL comes from your company, or from an authority of its own as in some managed services, put that authority in the same file, and add `&sslrootcert=/etc/fixes/ca.pem` to both database addresses.

`httpsProxy` and `noProxy` are only for the requests of the server to the provider, GitHub and the model endpoint, not for the database.

## Remove Fixes

`helm uninstall fixes --namespace fixes` removes the Deployment and the Service. The database and the Secrets stay.
