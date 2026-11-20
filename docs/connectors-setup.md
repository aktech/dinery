# Connector setup: what each install does by itself

Every dine install sets up its connectors with its owner's own accounts only. The dine project registers nothing, hosts nothing and relays nothing that an install depends on, and no client ID or secret ships in the binary. Goal: the fewest steps the provider allows, and only clicks and sign-ins: dine never asks the owner to run a script or paste a command into a cloud shell.

Researched 2026-11-29 from each provider's current docs (quotes and URLs below).

## Summary

| Connector | What the owner does | Automatic | Needs a public address? |
|---|---|---|---|
| Google Cloud | One Google consent through the owner's Google OAuth client (the client: see Google below) | Pool, OIDC provider with dine's key inline, service account, roles, check; the consent's token revoked | No |
| AWS | Sign in, tick the IAM acknowledgement, Create (quick-create); where the fleet hosts no template: upload the file dine saved, name the stack, Next, tick, Submit | Stack with trust anchor, role, profile; it reports back; session check | The fleet's connect callback, on the relay's host |
| Azure | Once: a device-code sign-in that makes the fleet's app. Then per account: one sign-in, pick the role | App with dine's certificate (no secret), role assignment, tokens | No |
| GitHub | Create GitHub App, Install (2 clicks on GitHub) | App, key, tokens every hour | No |
| Cloudflare | Create an API token on a page dine prefills, paste it | Check, scope, guard | No |
| Google (Gmail, Drive, Docs, Calendar) | Make a Web client in Google Auth Platform (no API exists), paste it | Everything after | No |

Why there are no shared project apps: Google's terms say "Developer credentials may not be embedded in open source projects" ([Google APIs Terms, 4.b](https://developers.google.com/terms)), and a shared GitHub App's single private key would let every install mint tokens for every other install's repositories. A per-install app or federation has neither problem.

## Google Cloud: one consent

**Owner's steps.** Settings > Connectors > Google Cloud > Connect Google Cloud (or `dine connect gcp`). Type the project id, pick what agents may do, Continue; Google asks once for consent; the card turns to Connected. It signs in through the owner's own Google OAuth client, the one Gmail and Drive use (below); with none set, the card says to add it first.

**Automatic** (`daemon/gcp_connect.rs`, `gcp_setup.rs`): with the consent's token, dine enables the APIs, checks every picked role cannot give out access, makes workload identity pool `dine-<hex>` with an OIDC provider holding only this connection's public key inline, the service account, the bindings, then revokes the token and gets in with its own key. Details: `docs/cloud.md#connect-google-cloud`.

**Why these steps remain.**
- Google lets nothing set up IAM without a Google sign-in, and a sign-in needs an OAuth client: the only one an install can own is the one the owner makes (below). A shared client is what Google's terms forbid.
- No public issuer is needed: the provider holds the keys, "when the IdP's OIDC metadata endpoint URL isn't publicly accessible. A maximum of 8 keys can be uploaded" ([WIF with other providers](https://cloud.google.com/iam/docs/workload-identity-federation-with-other-providers)).

## AWS: CloudFormation console, clicks only

**Owner's steps.** Settings > Connectors > AWS > Connect AWS, pick the access, Continue to AWS. Then:
- **Fleet hosts dine's template in S3** (`scripts/publish-aws-template.sh`, once): the quick-create page opens with every parameter filled in. Sign in, tick the IAM acknowledgement, Create stack.
- **Otherwise:** dine saves its template as `dine-aws.yaml`, this connection's parameters filled in as their defaults (`rolesanywhere::upload_template`), and opens the console's Create stack page. Choose Upload a template file, pick the file, Next, name the stack (any name), Next, Next, tick the IAM acknowledgement, Submit.

Either way the stack's one-time Lambda reports the trust anchor, profile and role to the fleet's connect callback with a one-time code (only its SHA-256 is kept, good for an hour, used once), pinned to the callback's certificate; dine gets a session with its own certificate and keeps `aws-<account>`. No access key exists. A test checks the uploaded file differs from dine's template only by the defaults.

**Why these steps remain.**
- Quick-create links need S3: "The templateURL parameter specifies the URL of the stack template located in an Amazon S3 bucket" ([quick-create links](https://docs.aws.amazon.com/AWSCloudFormation/latest/UserGuide/cfn-console-create-stacks-quick-create-links.html)). An install without AWS credentials cannot put one there, and hosting it for others is what this design forbids.
- "Upload a template file" takes a local file but no parameters from a link ([create stack](https://docs.aws.amazon.com/AWSCloudFormation/latest/UserGuide/cfn-console-create-stack.html)), so the file carries them as defaults; the stack name is still typed.
- The stack must tell dine its ARNs, so the fleet needs its connect callback (`docs/relay.md#connect-awss-callback`), on its own relay host. Without one, Connect AWS says so.
- IAM OIDC providers fetch keys from a public issuer and take no inline keys ([CreateOpenIDConnectProvider](https://docs.aws.amazon.com/IAM/latest/APIReference/API_CreateOpenIDConnectProvider.html)), so Roles Anywhere, whose trust anchor holds the CA itself ([trust model](https://docs.aws.amazon.com/rolesanywhere/latest/userguide/trust-model.html)), is the keyless way.

## Azure: the fleet's own Entra app, made in one sign-in

**Owner's steps** (`docs/cloud.md#connect-azure`):

1. Once per fleet, Set up Azure (once): copy the code the card shows, sign in on Microsoft's device page, accept `AppRegistration.Create`. dine makes the fleet's multi-tenant Entra app with its own certificate as the only credential (no secret) and drops the Graph token.
2. Connect Azure: sign in, pick the subscription or resource group and the role, Give the role and connect.

**Automatic:** the app, its certificate, its service principal's role assignment, every token after (client assertions signed with the certificate). Code: `daemon/azure_setup.rs`, `daemon/azure_connect.rs`.

**Why these steps remain.**
- Before the fleet has an app, something must sign the owner in to Graph. Set up Azure uses Microsoft's public Microsoft Graph Command Line Tools client with the device code flow, so it needs no redirect address of dine's. A directory whose Conditional Access blocks device code ("a high-risk authentication method", [authentication flows](https://learn.microsoft.com/en-us/entra/identity/conditional-access/concept-authentication-flows)) uses the fallback: `scripts/azure-app.sh` with the owner's own `az` sign-in.
- Making an app needs only `AppRegistration.Create`, which a member has unless an admin turned app registration off ([create application](https://learn.microsoft.com/en-us/graph/api/application-post-applications), [delegate app roles](https://learn.microsoft.com/en-us/entra/identity/role-based-access-control/delegate-app-roles)). The certificate goes in at creation: `addKey` "can't" add the first one ([addKey](https://learn.microsoft.com/en-us/graph/api/application-addkey)).
- Giving the role is a second, ARM-scoped sign-in through the fleet's new app: the role is the owner's choice, and it needs Owner, User Access Administrator or RBAC Administrator there.
- Federated credentials (no key at all) need an issuer Entra fetches: "Microsoft Entra ID uses this issuer URL to fetch the keys" ([create trust](https://learn.microsoft.com/en-us/entra/workload-id/workload-identity-federation-create-trust)); inline keys are not documented, so the certificate stays the way that needs no public address.
- The app is the fleet's own, in the owner's directory: the multi-tenant publisher-verification block applies to apps from other tenants, not "apps that are registered in your tenant" ([user consent](https://learn.microsoft.com/en-us/entra/identity/enterprise-apps/configure-user-consent)).

## GitHub: the install's own GitHub App

Already the minimum: Connect GitHub posts dine's manifest, the owner clicks Create GitHub App, then picks repositories and Install (`docs/connectors.md#github`). The app is private to the owner's account or organization, its key stays in the control plane, tokens are minted every hour. GitHub's manifest flow makes the app and returns its key in one step ([manifest flow](https://docs.github.com/en/apps/sharing-github-apps/registering-a-github-app-from-a-manifest)); a private app "can only be installed on the user or organization account that owns the app" ([public or private](https://docs.github.com/en/apps/creating-github-apps/registering-a-github-app/making-a-github-app-public-or-private)).

## Cloudflare: a token from a prefilled page

Closest fully automated way: Cloudflare's dashboard takes a link that prefills an API token's permissions and name ([token template URLs](https://developers.cloudflare.com/fundamentals/api/how-to/account-owned-token-template/)). Add a Cloudflare token opens it with the needed permissions filled in (each listed permission carries its documented key in `connectors.json`; `tokenTemplate` in `web/src/cloudflare-view.ts` builds the link, the optional ones left to the owner): check, pick the zones, Continue, Create, paste the token into dine, which checks it and what it reaches. Cloudflare drops an unknown key silently, so a key it no longer knows just leaves that permission to add by hand.

Why not an OAuth client made by dine: Cloudflare has an API for it (`POST /accounts/{id}/oauth_clients`, [create](https://developers.cloudflare.com/api/resources/iam/subresources/oauth_clients/methods/create/)), but calling it needs an API token with OAuth Client Write first, so it adds a step instead of removing one. Owners who already have a client keep the OAuth way (`docs/connectors.md#cloudflare`).

## Google (Gmail, Drive, Docs, Calendar): the one step no API covers

**Proved not automatable.** No API creates a standard OAuth client or consent screen for Google accounts. "The IAP OAuth Admin API was shut down on March 19, 2026. You can no longer create or manage OAuth brands or clients programmatically" ([programmatic OAuth clients](https://cloud.google.com/iap/docs/programmatic-oauth-clients)); `gcloud iam oauth-clients` is for Workforce Identity Federation's external identity providers ([workforce OAuth apps](https://docs.cloud.google.com/iam/docs/workforce-oauth-app)).

**No other auth mechanism avoids it:**
- Device flow allows only openid, email, profile, `drive.appdata`, `drive.file` and YouTube ([allowed scopes](https://developers.google.com/identity/protocols/oauth2/limited-input-device#allowedscopes)): no Gmail, no `drive.readonly`.
- Service accounts reach a person's Gmail only through Workspace domain-wide delegation, set in the Admin console, and never for a personal account.
- A Desktop client allows only loopback redirects ("Custom URI schemes are no longer supported", [native apps](https://developers.google.com/identity/protocols/oauth2/native-app)), so it cannot return to an install reached from another device.

**Closest: Personal mode, one page.** A Google Auth Platform project in Personal mode works only for the account that made it, and "Personal mode apps do not require OAuth app verification, are not subject to the OAuth user cap or 7-day test user token expiration, and do not display the unverified app screen" ([Manage app audience](https://support.google.com/cloud/answer/15549945), [Personal mode onboarding](https://support.google.com/cloud/answer/15544987#personal-mode-onboarding)). Its onboarding page makes the project, branding and client in one go; Google's own Workspace CLI guide links it as `console.cloud.google.com/auth/overview/personal?apis=...&clientType=desktop&isAgent=true` ([Workspace CLI](https://developers.google.com/workspace/guides/workspace-cli)), but those parameters are documented nowhere else, and they pick a Desktop client, whose loopback-only redirect cannot return to an install opened from another device. dine needs a Web application client with `https://<this app>/connectors/callback` as its redirect, and whether Personal-mode onboarding offers that type is not documented. So today the card asks for a Web client (Google Auth Platform > Clients > Create client, the redirect URI it shows), the secret is sealed in the control plane, and the first sign-in shows any mistake. Not built yet: checking a pasted client at once against Google's token endpoint (a wrong client answers `invalid_client`, a right one with a dummy code `invalid_grant`, [errors](https://developers.google.com/identity/protocols/oauth2/web-server)); it would make every test and fresh-install step that stores a placeholder client call Google. A Workspace account's admin may still have to allow restricted services. Outside Personal mode: restricted scopes such as `gmail.readonly` need an annual CASA assessment ([restricted scopes](https://support.google.com/cloud/answer/13465431)), and Testing status ends refresh tokens after 7 days.

## Security model

- **Nothing shared between installs.** Each connection has its own key (GCP: a P-256 key per connection; AWS: a CA and certificate per connection; Azure: the fleet's certificate on its own app). A key reaches only what its owner's consent or stack set up.
- **What leaves dine is public**: a JWKS without its private member, a CA certificate, names and roles. The AWS template also carries the one-time code, as the quick-create link does: good for an hour, once, and useless without dine's certificate key.
- **Escalation is checked before anything is made** (GCP: role permissions read with the consent; AWS: managed policy ARNs only; Azure: role definitions read before assignment, `docs/cloud.md`).
- **The consent paths keep the owner's token** in memory or sealed only while setting up, then revoke it.

## Not verified

No real Google Cloud, AWS, Azure, Cloudflare or Google account was available where this was built. Real runs are still needed for: the console's Create stack page (`#/stacks/create`) and its upload with the defaults filled in, and the Cloudflare token template keys.
