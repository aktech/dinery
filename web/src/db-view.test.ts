import { test } from "node:test";
import assert from "node:assert/strict";
import { dbAddRequest, dbLine, dbTestMachines, dbTestWords, dbTls, dbTlsWords, dbVar, knownNetworks, parseTimeout, type DbForm } from "./db-view.ts";

const d = { engine: "postgres", host: "10.20.0.1", port: 5432, database: "analytics", user: "agents", network: "wg-ops", sslmode: "verify-full", ca: false, read_only: true };

test("a database's row reads as where it is, its network, its TLS and its timeout", () => {
	assert.equal(dbLine(d), "agents@10.20.0.1:5432/analytics · wg-ops · verify-full");
	assert.equal(dbLine({ ...d, tls_name: "db.example.com", statement_timeout_ms: 30_000 }), "agents@10.20.0.1:5432/analytics · wg-ops · verify-full as db.example.com · stops after 30 s");
	// Like the CLI, a part of a second rounds up.
	assert.equal(dbLine({ ...d, sslmode: "disable", statement_timeout_ms: 1500 }), "agents@10.20.0.1:5432/analytics · wg-ops · disable · stops after 2 s");
});

test("its TLS is said in words: what is checked, against what", () => {
	assert.equal(dbTls({ ...d, sslmode: "require", tls_name: "db.example.com" }), "require");
	assert.equal(dbTlsWords(d), "Encrypted, the certificate checked against the public web roots and the name 10.20.0.1");
	assert.equal(dbTlsWords({ ...d, ca: true, tls_name: "db.example.com" }), "Encrypted, the certificate checked against its own CA and the name db.example.com");
	assert.equal(dbTlsWords({ ...d, sslmode: "require" }), "Encrypted, the certificate not checked");
	assert.equal(dbTlsWords({ ...d, sslmode: "disable" }), "Not encrypted: plain TCP, on a private address only");
});

test("a test report reads like dine db test says it", () => {
	const t = { user: "agents", server: "PostgreSQL 16.4", superuser: false, writable_tables: 0, can_create: false };
	assert.equal(dbTestWords(t), "Logged in as agents on PostgreSQL 16.4. This role can only read.");
	assert.equal(
		dbTestWords({ ...t, writable_tables: 1 }),
		"Logged in as agents on PostgreSQL 16.4. This role can write (it can change 1 table). dine's read-only guard is a second layer, not a substitute: give agents a read-only role, for example: CREATE ROLE agents LOGIN PASSWORD '...'; GRANT pg_read_all_data TO agents;",
	);
	assert.match(dbTestWords({ ...t, superuser: true, writable_tables: 3, can_create: true }), /can write \(it is a superuser, it can change 3 tables, it can create objects\)/);
});

test("sandboxes find a database in a variable named after it", () => {
	assert.equal(dbVar("warehouse"), "DATABASE_URL_WAREHOUSE");
	assert.equal(dbVar("billing-eu.2"), "DATABASE_URL_BILLING_EU_2");
});

test("a statement timeout is typed in whole seconds and sent in ms", () => {
	assert.deepEqual(parseTimeout(""), {});
	assert.deepEqual(parseTimeout(" 30 "), { ms: 30_000 });
	assert.match(parseTimeout("0").problem ?? "", /leave it empty for none/);
	assert.match(parseTimeout("1.5").problem ?? "", /whole seconds/);
	assert.match(parseTimeout("90000").problem ?? "", /a day/);
});

const form: DbForm = { name: " Warehouse ", engine: "postgres", host: " 10.20.0.1 ", port: "", database: "analytics", user: "agents", password: "s3cret", network: "wg-ops", sslmode: "verify-full", tlsName: "", ca: "", readOnly: true, timeout: "", tags: "work, Ops" };

test("adding a database sends it read-only, on 5432, with seconds as ms and the CA only when given", () => {
	assert.deepEqual(dbAddRequest(form), {
		request: { op: "db_add", name: "warehouse", engine: "postgres", host: "10.20.0.1", port: 5432, database: "analytics", user: "agents", password: "s3cret", network: "wg-ops", sslmode: "verify-full", read_only: true, tags: ["work", "ops"] },
	});
	const r = dbAddRequest({ ...form, port: "6432", tlsName: " db.example.com ", ca: "-----BEGIN CERTIFICATE-----\n", readOnly: false, timeout: "45" }).request;
	assert.equal(r?.port, 6432);
	assert.equal(r?.tls_name, "db.example.com");
	assert.equal(r?.ca, "-----BEGIN CERTIFICATE-----\n");
	assert.equal(r?.read_only, false);
	assert.equal(r?.statement_timeout_ms, 45_000);
	// Only verify-full checks a name and a CA, so only it sends them.
	const plain = dbAddRequest({ ...form, sslmode: "require", tlsName: "db.example.com", ca: "pem" }).request;
	assert.equal(plain?.tls_name, undefined);
	assert.equal(plain?.ca, undefined);
});

test("a database form that cannot be sent says what is missing", () => {
	assert.equal(dbAddRequest({ ...form, name: " " }).problem, "Name it");
	assert.equal(dbAddRequest({ ...form, host: "" }).problem, "Give the host the machine connects to");
	assert.equal(dbAddRequest({ ...form, network: "" }).problem, "Give the network it is reached from");
	assert.equal(dbAddRequest({ ...form, password: "" }).problem, "Give the role's password");
	assert.match(dbAddRequest({ ...form, port: "70000" }).problem ?? "", /70000 is not a port/);
	assert.match(dbAddRequest({ ...form, timeout: "0" }).problem ?? "", /leave it empty/);
	assert.equal(dbAddRequest({ ...form, engine: "mysql" }).problem, "MySQL is not supported yet: dine's database proxy speaks Postgres only");
});

test("networks the fleet's machines are on are offered, each once", () => {
	assert.deepEqual(knownNetworks([{ id: "a", name: "a", networks: ["wg-ops", "lab"] }, { id: "b", name: "b", networks: null }, { id: "c", name: "c", networks: ["lab"] }]), ["lab", "wg-ops"]);
});

test("a test is offered from machines on the database's network first, here first among equals", () => {
	const ms = [
		{ id: "a", name: "alpha", networks: [] },
		{ id: "b", name: "beta", networks: ["wg-ops"] },
		{ id: "h", name: "home", networks: ["wg-ops"] },
		{ id: "u", name: "unknown", networks: null },
	];
	assert.deepEqual(dbTestMachines("wg-ops", ms, "h"), [
		{ id: "h", name: "home", on: true, detail: "On wg-ops" },
		{ id: "b", name: "beta", on: true, detail: "On wg-ops" },
		{ id: "u", name: "unknown", on: false, detail: "Its networks are not known yet" },
		{ id: "a", name: "alpha", on: false, detail: "Not on wg-ops" },
	]);
});
