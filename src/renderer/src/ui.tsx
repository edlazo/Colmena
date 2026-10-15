import type { CSSProperties, ReactNode } from 'react'

/** Ícono de Material Symbols. Es decoración: lo que dice, lo dice también el texto al lado. */
export function Icon({ name, fill = false, size, style }: { name: string; fill?: boolean; size?: number; style?: CSSProperties }) {
  return (
    <span className={fill ? 'icon icon-fill' : 'icon'} aria-hidden="true" style={size ? { fontSize: size, ...style } : style}>
      {name}
    </span>
  )
}

/** Celda de panal con un ícono o un texto adentro. */
export function Hex({
  size = 28,
  background,
  color,
  children,
  label
}: {
  size?: number
  background: string
  color: string
  children: ReactNode
  /** Si dice algo que no está escrito al lado, se lee con el lector de pantalla. */
  label?: string
}) {
  return (
    <span
      className="hex"
      role={label ? 'img' : undefined}
      aria-label={label}
      aria-hidden={label ? undefined : true}
      style={{ width: size, height: Math.round(size * 1.1547), background, color }}
    >
      {children}
    </span>
  )
}

/** Logo de Colmena: una celda de miel con el centro vacío, igual que el ícono de la app. */
export function Logo({ size = 30 }: { size?: number }) {
  return (
    <svg width={size} height={Math.round(size * 1.125)} viewBox="0 0 32 36" aria-hidden="true">
      {/* Dos hexágonos regulares con el mismo centro (16, 18): el hueco mide la mitad de la celda. */}
      <path
        d="M16 1 30.72 9.5v17L16 35 1.28 26.5v-17ZM16 9.5 8.64 13.75v8.5L16 26.5l7.36-4.25v-8.5Z"
        fill="#F2B01E"
        fillRule="evenodd"
      />
    </svg>
  )
}
