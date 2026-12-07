declare module "*?url" {
  const src: string;
  export default src;
}

interface ImportMetaEnv {
  readonly VITE_SHOW_DESIGN_BADGE?: string;
}

interface ImportMeta {
  readonly env: ImportMetaEnv;
}
