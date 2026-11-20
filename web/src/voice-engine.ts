// The one shape every way of hearing and speaking takes in voice mode
// (docs/voice.md): the stream through dined to the owner's own speech servers, or the
// browser's own engines as the fallback. The conversation (voice-session.ts)
// sees only this.

import type { VoiceEvent } from "./voice-frames";

/** What an engine hears: `ready` once listening, `partial` words of the
 * turn so far (each replaces the last), `start` the moment the owner
 * starts talking (barge-in: speech stops), `turn` the turn's final words,
 * `spoken` when speech `id` has finished playing, `error` in plain words. */
export type EngineEvent = VoiceEvent;

export interface VoiceEngine {
	/** Which engine this is, for the bar: "Local speech" or "This browser (on device)". */
	readonly name: string;
	/** Starts the microphone and listening; events go to `on`. Resolves
	 * once the microphone is open, or rejects saying why in plain words. */
	start(on: (e: EngineEvent) => void): Promise<void>;
	/** Queues `text` to be spoken after what is queued; returns its id,
	 * whose `spoken` event comes when it has finished playing. */
	speak(text: string): number;
	/** Stops speech at once and drops the queue. */
	hush(): void;
	/** Whether anything is being spoken or queued now. */
	speaking(): boolean;
	/** Lets the microphone go and resolves once the words of what was
	 * said until then have come, as `turn` events (engines that hear on a
	 * server); then close(). */
	finish?(): Promise<void>;
	/** Ends listening and speech and lets the microphone go. */
	close(): void;
}
