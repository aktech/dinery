fetch("/data.txt")
	.then((r) => r.text())
	.then((t) => {
		document.title = "preview-" + t.trim();
		document.getElementById("out").textContent = "Served from the sandbox: " + t.trim();
	});
document.getElementById("big").addEventListener("click", () => {
	document.title = "clicked-in-sandbox";
	document.getElementById("big").textContent = "Clicked";
});
