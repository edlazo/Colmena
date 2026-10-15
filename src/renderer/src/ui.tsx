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

/** Logo de Colmena: una celda de miel con el centro verde, igual que el ícono de la app. */
export function Logo({ size = 30 }: { size?: number }) {
  return (
    <svg width={size} height={Math.round(size * 1.125)} viewBox="0 0 32 36" aria-hidden="true">
      <path d="M16 1.5 30.5 9.8v16.4L16 34.5 1.5 26.2V9.8Z" fill="#F2B01E" />
      <path d="M16 11 22.9 15v8L16 27l-6.9-4v-8Z" fill="#004A39" />
    </svg>
  )
}
