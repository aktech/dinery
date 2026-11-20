declare module "*.css";
/** A font file: build.mjs gives its hashed address. */
declare module "*.woff2" {
	const url: string;
	export default url;
}
