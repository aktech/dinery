// Hands the person a file made in the page: a run's or a document's download.

export function saveFile(name: string, text: string | Uint8Array<ArrayBuffer>, type: string) {
	const a = document.createElement("a");
	a.href = URL.createObjectURL(new Blob([text], { type }));
	a.download = name;
	a.click();
	setTimeout(() => URL.revokeObjectURL(a.href), 0);
}
