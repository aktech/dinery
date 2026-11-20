# Keeping secrets out of agent sandboxes: what others do

dine's rule: nothing credential-like enters the sandbox VM. Not a key, not a token, not a signature, not a session key, even a short-lived one. This page surveys how other products keep secrets away from untrusted code, then explains what dine does and why.

Each entry says what the product does, whether the secret reaches the workload, and where the claim comes from. Anything a source did not state is marked "not stated". Sources were read in November 2026.

## Proxies that add the secret to requests

### Fly.io tokenizer

An HTTP proxy that adds third-party API credentials to outgoing requests. The secret is encrypted (sealed) to the proxy's public key, and the client sends only the sealed blob in a header. The proxy decrypts it, checks the client, adds the credential, and forwards the request over HTTPS. A sealed secret can be limited to certain hosts (`allowed_hosts` or a host pattern), so a compromised client cannot send it to an echo service to read it back.

Does the secret reach the workload: no, the workload holds only the sealed form. For some processors (JWT signing, Google service accounts, GitHub Apps) the README says the caller never sees any plaintext credential; the signed JWT and access token exist only in the proxy's memory. The person who sealed the secret did handle the plaintext. Client-to-proxy traffic is plain HTTP, so the README assumes a private network.

Source: [superfly/tokenizer](https://github.com/superfly/tokenizer)

### aws-sigv4-proxy

A proxy that takes plain, unsigned HTTP requests, signs them with AWS Signature Version 4, and forwards them to the host in the `Host` header. It finds AWS credentials the normal AWS SDK way (environment, `~/.aws`, or an instance or task role) and can assume a role.

Does the secret reach the workload: the credentials live with the proxy and the client sends unsigned requests, so the client needs none. The README does not say anything further about exposure (for example through logs).

Source: [awslabs/aws-sigv4-proxy](https://github.com/awslabs/aws-sigv4-proxy)

### E2B

E2B offers two options. Plain environment variables (`envs`) are readable by any code in the sandbox. Secrets are stored with E2B, referenced by name, and the egress proxy injects the real value into matching outbound HTTPS requests outside the sandbox. Secret values are write-only through the API.

Does the secret reach the workload: with `envs`, yes. With Secrets, no, but E2B warns that any process in the sandbox can still use the key's permissions, and that the destination receives the value, so only trusted destinations should get it. A search result said the injection feature is in public beta; the secrets page itself did not state this.

Sources: [E2B Secrets](https://docs.e2b.dev/secrets), [E2B Grok Build guide (envs vs Secrets)](https://docs.e2b.dev/agents/grok)

### Daytona

Secrets are organisation-scoped and encrypted. A sandbox's environment variable gets a placeholder (`dtn_secret_...`), and the proxy swaps in the real value only in HTTPS request headers (not bodies, not query strings, never plain HTTP), only to hosts on the secret's allowlist. It also rewrites an echoed real value back to the placeholder in responses.

Does the secret reach the workload: no. The docs warn that a secret with no host list is substituted for every host, including one the sandbox controls.

Source: [Daytona Secrets](https://www.daytona.io/docs/en/secrets/)

### Omnigent Omnibox

Omnigent is an open-source agent framework; Omnibox is its OS-level sandbox. Its docs say it hides credentials from the agent and brokers access to them. A credential proxy swaps a placeholder for the real value on allowed outbound requests. Dotfiles such as `.env` and `.ssh/` are hidden by default.

Its `git_ssh` binding is close to dine's SSH design: the trusted parent process holds the private key and runs OpenSSH itself, the sandbox gets only a git transport helper and a private Unix socket, and the parent checks resolved addresses against allowed ranges and verifies the host key. Each binding covers one repository and fetch (push only if allowed), with no shell or arbitrary commands.

Does the secret reach the workload: no, per the docs. This is from Omnigent's own docs only; I did not find an independent review.

Source: [Omnibox (OS Sandbox)](https://omnigent.ai/docs/policies/os-sandbox)

## Session brokers that run the protocol themselves

### HashiCorp Boundary

Boundary separates two modes. Credential brokering fetches a credential from a store and gives it to the user, who then logs in to the target (SSH, TCP, RDP). Credential injection gives the credential to a Boundary worker, which logs in to the target on the user's behalf. Injection works for SSH (certificates, username and password, username and key) and RDP.

Does the secret reach the workload: with brokering, yes (the user receives it, even if a helper hides it from view). With injection, no: the docs say the user never sees the credential.

Source: [Boundary credential management](https://developer.hashicorp.com/boundary/docs/concepts/credential-management)

### StrongDM

A protocol-aware proxy for databases, servers and clusters. It adds the credential on the last hop between its proxy and the target, and its docs say credentials are never sent to a client in any form. Decrypting a credential needs both a valid proxy and a valid user session.

Does the secret reach the workload: no, per StrongDM's own docs. Claims about AI agents come from its marketing, not technical docs.

Source: [StrongDM credentials and secrets management](https://docs.strongdm.com/concepts/security/credentials-and-secrets-management)

### Teleport

Teleport gives users short-lived certificates and routes SSH, app, database and Kubernetes access through its proxy. For databases, the Teleport Database Service logs in to the database itself (for self-hosted Postgres, with mutual TLS and a Teleport-signed client certificate) and relays the client's traffic. For web apps, Teleport adds a JWT it signed in a `Teleport-Jwt-Assertion` header, and can rewrite headers to carry it. For SSH, the proxy normally cannot see the encrypted session; only in "recording proxy mode" does it decrypt (terminate) SSH.

Does the secret reach the workload: the backend secret (database login, app secret) stays with Teleport. But the client always holds a short-lived Teleport certificate, which is a credential.

Sources: [Teleport core concepts](https://goteleport.com/docs/core-concepts/), [Database access with self-hosted Postgres](https://goteleport.com/docs/enroll-resources/database-access/enrollment/self-hosted/postgres-self-hosted/), [App access JWT](https://goteleport.com/docs/enroll-resources/application-access/jwt/introduction/), [Session recording](https://goteleport.com/docs/reference/architecture/session-recording/)

### Cloudflare Access for SSH and databases

For SSH ("Access for Infrastructure"), Cloudflare's SSH proxy ends the user's SSH session and opens its own connection to the server, logging in with a short-lived certificate from the Cloudflare SSH CA. The user's SSH client authenticates to the proxy with "none", because the WARP client already proved who the user is. An older flow (`cloudflared access ssh-gen`) generates a short-lived certificate on the user's machine for the SSH client to use.

For databases, Cloudflare documents `cloudflared access tcp`, which checks identity at Access and then tunnels TCP. I found no Cloudflare page saying it injects or brokers the database login; that part is not stated.

Does the secret reach the workload: in the newer SSH flow, no (the proxy holds the certificate). In the legacy flow, a short-lived certificate is on the client. For databases, not stated.

Sources: [Access for Infrastructure SSH blog](https://blog.cloudflare.com/intro-access-for-infrastructure-ssh/), [SSH with Access for Infrastructure](https://developers.cloudflare.com/cloudflare-one/connections/connect-networks/use-cases/ssh/ssh-infrastructure-access/), [Legacy short-lived certificates](https://developers.cloudflare.com/cloudflare-one/access-controls/applications/non-http/short-lived-certificates-legacy/), [Tunnel and Access with Postgres](https://blog.cloudflare.com/cloudflare-tunnel-for-postgres/)

## Identity proxies and short-lived credentials

### HashiCorp Vault Agent and Vault Proxy

Vault Agent logs in to Vault and renders secrets into files or environment variables for the app (templates). Vault Proxy forwards Vault API calls and can attach its own auto-auth token, so the client does not need a Vault token.

Does the secret reach the workload: with Agent templates, yes, by design. With Proxy, the Vault token stays in the proxy, but whatever secret the client asks Vault for comes back to the client (my reading; the page does not say it filters responses).

Sources: [Vault Agent templates](https://developer.hashicorp.com/vault/docs/agent-and-proxy/agent/template), [Vault Proxy](https://developer.hashicorp.com/vault/docs/agent-and-proxy/proxy)

### kube-oidc-proxy and Pinniped

kube-oidc-proxy sits in front of a Kubernetes API server, checks the user's OIDC token, and forwards the request using impersonation. The client holds OIDC ID and refresh tokens. The repository was archived in May 2024.

Pinniped exchanges a user's login for a short-lived mTLS client certificate that kubectl uses. With its impersonation proxy, the certificate is signed by Pinniped and the proxy forwards requests as the user.

Does the secret reach the workload: the cluster's own admin credentials do not, but the client holds a token or short-lived certificate.

Sources: [jetstack/kube-oidc-proxy](https://github.com/jetstack/kube-oidc-proxy), [Pinniped architecture](https://pinniped.dev/docs/background/architecture/)

### Tailscale

Tailscale SSH does not use SSH keys for user login: the connection is authenticated by Tailscale node keys over WireGuard, the SSH client uses auth type "none", and `tailscaled` on the server applies the tailnet policy. App connectors only route traffic to SaaS apps; the docs do not mention credentials, and access control is left to the app. tsidp is an OIDC/OAuth provider that issues tokens based on tailnet identity, supports the MCP authorization spec, and can do RFC 8693 token exchange.

Does the secret reach the workload: for Tailscale SSH, no SSH key is involved, but the machine holds a Tailscale node key, which is itself a credential. tsidp hands tokens to clients.

Sources: [Tailscale SSH](https://tailscale.com/kb/1193/tailscale-ssh), [App connectors](https://tailscale.com/kb/1281/app-connectors), [tailscale/tsidp](https://github.com/tailscale/tsidp)

## Hosted sandboxes that pass secrets in

### Modal

Secrets are attached to a function and appear in the container as environment variables (`os.environ["MY_PASSWORD"]`).

Does the secret reach the workload: yes.

Source: [Modal secrets](https://modal.com/docs/guide/secrets)

### OpenAI (Codex cloud, Agents API)

In Codex cloud, environment variables last the whole task, while secrets are only available to setup scripts and are removed before the agent phase starts. Internet access in the agent phase is off by default. The Agents API security guide recommends keeping third-party credentials outside the environment: sandbox code uses a placeholder and a network proxy supplies the real secret for approved hosts. Remote MCP servers are called from OpenAI's service. I found no OpenAI page that fully explains how connector credentials are held for Codex cloud; not stated.

Does the secret reach the workload: Codex cloud secrets reach the setup phase, not the agent phase. With the Agents API proxy pattern, no.

Sources: [Codex cloud environments](https://learn.chatgpt.com/docs/environments/cloud-environment), [Agents API environment security](https://developers.openai.com/api/docs/guides/agents-api/environments/security)

### Anthropic (Claude Code, Managed Agents)

On Claude Code on the web, GitHub credentials stay encrypted on Anthropic's servers and never enter the session's VM; a GitHub proxy attaches the credential on the server side. Inside the sandbox, git authenticates to that proxy with a scoped credential that the proxy checks (for example, push only to the configured branch). Network secrets added to a cloud environment are also attached to matching requests after they leave the session. Locally, Claude Code's sandboxed bash reaches the network only through a proxy outside the sandbox that enforces allowed domains.

In Managed Agents (beta), vault secrets live outside the sandbox: MCP credentials never enter it, and an environment-variable credential appears to code as a placeholder, limited to its allowed hosts.

Does the secret reach the workload: the real credential does not. On Claude Code on the web, the sandbox does hold a scoped proxy credential, which dine's rule would not allow.

Sources: [Claude Code in the cloud](https://code.claude.com/docs/en/claude-code-on-the-web), [Claude Code sandboxing](https://www.anthropic.com/engineering/claude-code-sandboxing), [Managed Agents sandbox boundaries](https://platform.claude.com/docs/en/managed-agents/secure-deployment-risks)

## What dine takes and why

### The four patterns

1. Hand the secret to the workload: Modal, Vault Agent templates, E2B `envs`, Boundary brokering, Codex setup secrets. Anything the agent runs can read it and send it anywhere.
2. Hand a short-lived credential to the workload: Teleport certificates, Pinniped certificates, kube-oidc-proxy tokens, Cloudflare's legacy SSH certificates, tsidp tokens, Claude Code on the web's scoped git credential. Less damage if it leaks, but while it is valid, whoever holds it can use it.
3. A proxy adds the secret to requests (injection): Fly tokenizer, aws-sigv4-proxy, E2B Secrets, Daytona, Omnibox's credential proxy, microsandbox. The workload holds a placeholder or nothing.
4. A broker runs the protocol itself (session brokering): Boundary injection, StrongDM, Teleport's database service, Cloudflare's SSH proxy, Omnibox's `git_ssh`. The broker logs in to the target and relays only the session's data.

### What dine does

For HTTP, dine already uses pattern 3. The sandbox sees a placeholder; microsandbox's proxy on the host swaps in the real value only in allowed headers and only to allowed hosts, and refuses with 403 elsewhere ([architecture.md](../internals.md#credentials)).

For SSH, dine uses pattern 4. HTTP injection cannot work for SSH: SSH logins are signed challenges inside an encrypted session, so there is no header to swap. Every way of letting the sandbox's own `ssh` log in would put something credential-like in the VM: the key, a forwarded agent (which signs on demand), a certificate, or the session's encryption keys. So dined runs the connection. The sandbox's `ssh` is a small program that sends dined only the destination and the remote command over its existing guest pipe. dined runs the host's OpenSSH client with an in-memory agent socket only dined can reach, pinned host keys, and only the key's allowed host patterns, then relays the remote command's input and output bytes. The sandbox never holds the key, a signature, or SSH transport keys. Omnibox's `git_ssh` is the closest published design; Boundary and StrongDM do the same for people at the network level.

### Why short-lived credentials are ruled out

A short-lived certificate or token is still a credential while it is valid. An agent tricked into misbehaving can copy it out and use it from elsewhere until it expires, and expiry is usually minutes to hours. dine's rule says nothing credential-like enters the VM, so pattern 2 is out even when the window is small. With patterns 3 and 4, a misbehaving agent can only act through dine's host-side proxy, so its actions stay limited to the allowed hosts and stop when the sandbox stops.

### Limits of dine's SSH approach

- Only command sessions through the shim: a remote command with its input, output and error streams. No port forwarding (`-L`, `-R`, `-D`), no agent forwarding, no X11, and no arbitrary `ssh -o` options.
- The host needs OpenSSH's `ssh` client installed.
- The sandbox can still run whatever the remote account allows. Brokering keeps the key secret; it does not limit what the session does. Give each key a least-privilege remote account (for example a git-only account, or a restricted command in `authorized_keys`).
- Like every injection or brokering design (E2B and Anthropic both say so), the agent can still use the access it was given, just not take it away with it.

## Kubernetes and the clouds

HTTP header injection (pattern 3) covers bearer tokens. Kubernetes client certificates, AWS request signing, and the token discovery the Google and Azure tools do need more. The products closest to dine's rule here:

### NVIDIA OpenShell

The closest match to dine's plan.
- AWS: the sandbox gets dummy keys. The proxy removes their signature and re-signs the request, and can keep refreshed STS credentials from `sts:AssumeRole` ([AWS provider](https://docs.nvidia.com/openshell/how-it-works/providers/aws)).
- GCP: a fake metadata server at `127.0.0.1:8174`, found through `GCE_METADATA_HOST`, hands out placeholder tokens that the proxy swaps ([Google Cloud provider](https://docs.nvidia.com/openshell/v0.0.116/providers/google-cloud.md)).


### Teleport for Kubernetes and AWS

- Kubernetes: the Kubernetes Service sends requests on to the API server with `Impersonate-User` and `Impersonate-Group` headers. The cluster must grant Teleport the right to impersonate ([access controls](https://goteleport.com/docs/enroll-resources/kubernetes-access/controls/)). The user's kubeconfig holds a short-lived certificate signed by Teleport's CA, not a cluster credential ([agent architecture](https://goteleport.com/docs/reference/architecture/agents/), [tsh reference](https://goteleport.com/docs/reference/cli/tsh/)).
- AWS: `tsh proxy aws` runs a local HTTPS proxy. It hands the AWS CLI made-up `AWS_ACCESS_KEY_ID`/`AWS_SECRET_ACCESS_KEY`, plus `AWS_CA_BUNDLE` and `HTTPS_PROXY`. The CLI keeps its real AWS hostnames, and the Application Service chains AssumeRole calls to reach the target role ([AWS CLI guide](https://goteleport.com/docs/enroll-resources/application-access/cloud-apis/aws-console/)). Teleport's code checks that each request was signed with those made-up keys, to prove it came from `tsh` ([Go package docs, mirror](https://pkg.go.dev/github.com/VersoriumX/teleport/lib/utils/aws); not verified against the upstream repo).

### Fly.io tokenizer for AWS

Its `sigv4_processor` re-signs an AWS request inside the proxy, so the client holds no AWS key ([README](https://github.com/superfly/tokenizer)).

### Two more patterns

5. A re-signing proxy. The client signs with a dummy key; the proxy checks that signature (so it knows which client sent it), then signs again with the real key (tokenizer's `sigv4_processor`, Teleport's AWS proxy, OpenShell; aws-sigv4-proxy without the check).
6. A proxy that knows each client by a token valid only at the proxy, then acts on the target with its own credential (Teleport's Kubernetes Service, kube-oidc-proxy, Pinniped's impersonation proxy). With dine's rule, the client's token must be a placeholder only that sandbox's pipe accepts, not a certificate.

### What dine takes, per provider

General: API responses can carry secrets back into the sandbox. Examples: an STS `AssumeRole` result, an Azure `listKeys` result, a Kubernetes `TokenRequest`, or an OAuth exchange ([Anthropic warning](https://platform.claude.com/docs/en/managed-agents/secure-deployment-risks)). Each proxy needs a deny list for calls that mint credentials. Scrubbing echoed values from responses, as Daytona does ([Daytona](https://www.daytona.io/docs/en/secrets.md)), is a useful second line of defense.

#### Kubernetes: pattern 6, plus pattern 4 on the upstream side
- dined runs a reverse proxy for each sandbox. The kubeconfig inside the sandbox points at it and carries a bearer placeholder that only that proxy accepts. dined logs in to the real cluster itself.
- Better scoping: impersonate a ServiceAccount whose RBAC sets the allowed namespaces and read-only verbs, so the cluster enforces the limits (Teleport's model, [controls](https://goteleport.com/docs/enroll-resources/kubernetes-access/controls/)). Checking URL paths in the proxy can be a second layer.
- exec, attach, cp and port-forward: kubectl 1.31 and later uses WebSockets by default, older versions use SPDY, and many proxies break SPDY ([Kubernetes blog](https://kubernetes.io/blog/2024/08/20/websockets-transition/), [KEP-4006](https://www.kubernetes.dev/resources/keps/4006/)). The proxy must pass through both upgrade types. The client side can be steered with `KUBECTL_REMOTE_COMMAND_WEBSOCKETS` and `KUBECTL_PORT_FORWARD_WEBSOCKETS` ([blog](https://kubernetes.io/blog/2024/08/20/websockets-transition/)).
- Unsupported: client-certificate kubeconfigs and exec credential plugins (for example `aws eks get-token`) inside the sandbox. Deny `serviceaccounts/token` (TokenRequest), and deny reading `secrets` by default, since both return real credentials.

#### AWS: pattern 5, with STS credentials kept inside dined
- Route traffic through dine's existing TLS-intercepting egress proxy (`HTTPS_PROXY` plus `AWS_CA_BUNDLE`), as Teleport does ([Teleport](https://goteleport.com/docs/enroll-resources/application-access/cloud-apis/aws-console/)), so real AWS hostnames still work. The AWS CLI accepts `AWS_CA_BUNDLE` ([CLI env vars](https://docs.aws.amazon.com/cli/latest/userguide/cli-configure-envvars.html)).
- `AWS_ENDPOINT_URL` sends every service to one URL, and `AWS_ENDPOINT_URL_<SERVICE>` sets one service. AWS CLI v2, boto3, Go v2 and JS v3 support this, but Go v1, Java 1.x and JS v2 do not ([endpoints](https://docs.aws.amazon.com/sdkref/latest/guide/feature-ss-endpoints.html)). That gap makes the proxy route more general.
- The proxy recomputes the signature with the sandbox's dummy secret to prove which sandbox sent the request. It then re-signs with STS credentials that dined got from AssumeRole with a session policy. OpenShell keeps refreshed AssumeRole credentials in the same way ([OpenShell](https://docs.nvidia.com/openshell/how-it-works/providers/aws)).
- Streaming: S3 chunk-signed uploads (`STREAMING-AWS4-HMAC-SHA256-PAYLOAD`) chain each chunk's signature to the one before ([S3 streaming](https://docs.aws.amazon.com/AmazonS3/latest/API/sigv4-streaming.html)). OpenShell does not support them ([OpenShell](https://docs.nvidia.com/openshell/how-it-works/providers/aws)). Trailer-checksum uploads with unsigned chunks need only the first signature re-signed ([trailers](https://docs.aws.amazon.com/AmazonS3/latest/API/sigv4-streaming-trailers.html)). Event streams (for example Transcribe) sign every frame in the same chain ([Transcribe](https://docs.aws.amazon.com/transcribe/latest/dg/how-streaming.html)), so dined would have to re-sign each frame. Plan for this or mark it unsupported.
- SigV4a (S3 Multi-Region Access Points) uses an ECDSA key derived from the secret key ([SigV4](https://docs.aws.amazon.com/IAM/latest/UserGuide/reference_sigv.html)). dined can derive that key from the real secret, but only if it implements SigV4a. Otherwise it is unsupported.
- Unsupported: S3 presigned URLs made in the sandbox, because they are signed with the dummy key, and a real one would be a bearer credential that carries the STS token ([presigned URLs](https://docs.aws.amazon.com/AmazonS3/latest/userguide/using-presigned-url.html)). Also unsupported: anything that signs locally with a real key, and `sts:AssumeRole`/`GetSessionToken`/`iam:CreateAccessKey` called from the sandbox (deny them).

#### GCP: pattern 3, behind a fake metadata server
- dined serves a metadata endpoint that returns placeholder access tokens. The egress proxy swaps them for real tokens on `*.googleapis.com`, which is OpenShell's design ([OpenShell](https://docs.nvidia.com/openshell/v0.0.116/providers/google-cloud.md)).
- Library support for `GCE_METADATA_HOST`:
  - Python google-auth reads it, but detects GCE by pinging `GCE_METADATA_IP` and checking for a `Metadata-Flavor: Google` header, over plain HTTP ([source](https://google-auth.readthedocs.io/en/latest/_modules/google/auth/compute_engine/_metadata.html)). Set both variables and return that header.
  - Go treats a set `GCE_METADATA_HOST` as "on GCE" ([metadata.go](https://github.com/googleapis/google-cloud-go/blob/main/compute/metadata/metadata.go)).
  - Node gcp-metadata reads it ([docs](https://docs.cloud.google.com/nodejs/docs/reference/gcp-metadata/latest/overview)).
  - gcloud CLI and Java: not verified.
- Unsupported: ID tokens (signed JWTs from the identity endpoint), GCS signed URLs, service-account key files, and `generateAccessToken`/`signBlob` results returned to the sandbox.

#### Azure: pattern 3, behind a fake managed-identity endpoint
- Use the App Service protocol. Set `IDENTITY_ENDPOINT` and `IDENTITY_HEADER`, and answer `GET ?resource=...&api-version=2019-08-01` with the header `X-IDENTITY-HEADER`. The JSON reply holds `access_token`, `expires_on`, `resource` and `token_type` ([App Service](https://learn.microsoft.com/en-us/azure/app-service/overview-managed-identity)). The egress proxy swaps the placeholder on `management.azure.com` and the other allowed hosts.
- Which code reads these variables:
  - azure-identity Python picks App Service when both are set and `IDENTITY_SERVER_THUMBPRINT` is not. `IMDS_ENDPOINT` selects Arc, and `MSI_ENDPOINT` selects Azure ML or Cloud Shell ([source](https://github.com/Azure/azure-sdk-for-python/blob/main/sdk/identity/azure-identity/azure/identity/_credentials/managed_identity.py)).
  - MSAL Python sends the header to `IDENTITY_ENDPOINT` with no host or scheme check ([source](https://raw.githubusercontent.com/AzureAD/microsoft-authentication-library-for-python/dev/msal/managed_identity.py)).
  - The Azure CLI uses MSAL's `ManagedIdentityClient` ([source](https://raw.githubusercontent.com/Azure/azure-cli/dev/src/azure-cli-core/azure/cli/core/auth/msal_credentials.py)), so `az login --identity` should follow the same variables. A test end to end: not verified.
  - Use App Service, not the Arc or Cloud Shell variables: it is the simplest protocol confirmed here.
- Unsupported: storage account keys (`listKeys`), user-delegation and SAS keys, and Key Vault secret values returned to the sandbox. Deny these, or treat them as user data the owner opts into. Client-secret or certificate service principals inside the sandbox are also unsupported.

## Databases

How the database proxies above handle Postgres, from their source and docs:

- **Teleport** ends the session: it reads the client's startup message, fakes `AuthenticationOk`, `BackendKeyData`, `ParameterStatus` and `ReadyForQuery`, parses every client message (`Query`, `Parse`, `Bind`, `Execute`, `FunctionCall`) and the server's results for its audit log, sends a cancel on a fresh upstream connection after checking access, disables plaintext fallback, and closes the upstream before writing the session's end, so an audit outage cannot hold a session open. It forwards the client's other startup parameters upstream ([engine.go](https://raw.githubusercontent.com/gravitational/teleport/master/lib/srv/db/postgres/engine.go), [connector.go](https://raw.githubusercontent.com/gravitational/teleport/master/lib/srv/db/postgres/connector.go)). With auto user provisioning it makes a database user per person and grants roles for the connection only ([docs](https://goteleport.com/docs/enroll-resources/database-access/auto-user-provisioning/postgres/)).
- **StrongDM** logs in on the last hop, restricts the session to the configured database by default ("Override Database") and records queries ([Postgres](https://docs.strongdm.com/admin/resources/datasources/postgresql)).
- **Boundary** treats Postgres as a TCP target, so it only brokers: the user's `psql` gets the real login ([injection is SSH and RDP only](https://developer.hashicorp.com/boundary/docs/credentials/configure-credential-injection)).
- **Vault's database engine** makes a user per requester with a lease and revokes it ([docs](https://developer.hashicorp.com/vault/docs/secrets/databases)). Under dine's rule this can only be the proxy's own upstream login.
- **PgBouncer** "allows only parameters it can keep track of" by default ([config](https://www.pgbouncer.org/config.html)), and SCRAM works through it only when the secrets are identical on both sides.

For a database dine takes pattern 4 (as for SSH), reached over the guest pipe, with PgBouncer's startup-parameter allowlist instead of Teleport's forward-all:

- **No route, only a pipe.** The sandbox reaches the proxy only through the pipe dined already holds into it (as `dine` in the sandbox does), so the sandbox has no address in the database's network at all, and dined knows which sandbox each connection comes from. A listener inside the guest on `127.0.0.1` carries each connection up that pipe.
- **A placeholder password, checked per sandbox.** Each sandbox and credential gets its own placeholder, derived on the host. The proxy accepts only that one from that sandbox's pipe. It is not secret: it opens nothing anywhere else.
- **dined decides who and where.** User, database and host come from the credential; what the client asks for is ignored (StrongDM's "Override Database").
- **Startup parameters on an allowlist.** Postgres applies any other startup parameter as a session default and `options` passes backend flags ([message formats](https://www.postgresql.org/docs/current/protocol-message-formats.html)), so forwarding them would let a client send `options=-c default_transaction_read_only=off`. Only `application_name`, `client_encoding`, `DateStyle`, `TimeZone` and `extra_float_digits` pass.
- **Its own SCRAM-SHA-256 (or md5) login upstream.** SCRAM cannot pass through a proxy that ends the session.
- **TLS to the database, verified.** `sslmode` is `verify-full` unless the credential says otherwise; never a plaintext fallback ([libpq](https://www.postgresql.org/docs/current/libpq-ssl.html): only `verify-full` protects against interception). The name checked can differ from the address dialled, for a relay on a WireGuard address in front of a managed database. Exactly one byte is read after the server's `S` (CVE-2021-23222).
- **Read-only in layers, the role first.** `default_transaction_read_only` can be undone with `SET` and "does not prevent all writes to disk" ([SET TRANSACTION](https://www.postgresql.org/docs/current/sql-set-transaction.html)), so the real guard is a role that can only read, which the UI and docs ask for. On top: every `Query` and `Parse` is checked statement by statement (a simple query can hold several), only `SELECT`, `SHOW`, `EXPLAIN` (not `EXPLAIN ANALYZE` of a write), `VALUES`, `TABLE`, `WITH` and transaction control pass, `FunctionCall` is refused, and the session starts with `default_transaction_read_only=on`.
- **The statement timeout is the proxy's.** A session setting can be reset by the client, so the proxy itself cancels a statement that runs past the limit, through a cancel on a fresh upstream connection.
- **Cancel requests mapped.** The client gets a key minted by the proxy; a cancel is honoured only on the same sandbox's pipe and translated to the real backend key.
- **An audit line per session** (sandbox, credential, start, end, bytes each way, statements, refusals), never the password, written after the upstream connection is closed so logging cannot hold a session open.
- **Placement and revocation.** A credential names the machine network it lives in; an agent granted it starts only on a machine on that network. Removing the grant or the credential closes its sessions at once.
- **Later: a user per sandbox.** Vault's database engine and Teleport's provisioning show the stronger form: the proxy logs in as a user made for that sandbox and dropped with it.

## Not verified

- Omnigent Omnibox: found only in Omnigent's own docs; no independent source.
- E2B Secrets "public beta" status: seen in a search summary, not on the page I read.
- Cloudflare database access: whether Cloudflare injects or brokers the database login is not stated in the pages I read.
- Teleport: whether `tsh` stores its short-lived certificates on disk was not confirmed from a page I read. Teleport Machine ID pages did not load.
- OpenAI Codex cloud: how MCP connector credentials are held is not documented in one place I could find.
- Vault Proxy: whether it can filter secrets out of responses is not stated; the reading above is mine.
- gcloud CLI and Java honoring `GCE_METADATA_HOST`, and `az login --identity` against a custom endpoint, end to end.
- StrongDM credential leasing (its page answered 404) and which SQL its policies can block; how `boundary connect postgres` hands the password to `psql`.
