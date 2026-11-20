// The sign-in proxy in front of the fleet ended this page's session. The
// app has stopped reconnecting; reloading the page signs in again.

import { Button, Icon, Logo } from "./ui";

export function SignedOut({ onSignIn }: { onSignIn: () => void }) {
	return (
		<main class="center" role="alert">
			<Logo height={28} />
			<h1>Signed out, sign in again</h1>
			<p class="hint">Your sign-in session ended, so dine stopped connecting.</p>
			<Button type="button" class="btn-primary" icon={Icon.refresh} onClick={onSignIn}>
				Sign in
			</Button>
		</main>
	);
}
