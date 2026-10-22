/** Lo que electron-vite toma de `.env.local` al armar la app. Ese archivo no va a git. */
interface ImportMetaEnv {
  readonly MAIN_VITE_GOOGLE_CLIENT_ID?: string
  readonly MAIN_VITE_GOOGLE_CLIENT_SECRET?: string
}
