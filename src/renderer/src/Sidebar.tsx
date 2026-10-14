import { SyncCard } from './SyncCard'
import { Hex, Icon, Logo } from './ui'

export interface NavItem<Id extends string> {
  id: Id
  label: string
  icon: string
  /** Texto de la insignia de miel, por ejemplo "2 por verificar". */
  badge?: string | null
}

/** Barra lateral: secciones, estado de la sincronización y la cuenta. */
export function Sidebar<Id extends string>({
  items,
  current,
  onNavigate,
  usuario,
  accountId
}: {
  items: NavItem<Id>[]
  current: Id
  onNavigate: (id: Id) => void
  usuario: string
  /** Sección que abre la cuenta al tocar el usuario. */
  accountId: Id
}) {
  return (
    <aside className="side">
      <div className="side-brand">
        <Logo />
        Colmena
      </div>

      <nav className="side-nav" aria-label="Secciones">
        {items.map((item) => (
          <button
            key={item.id}
            type="button"
            className="nav-link"
            aria-current={item.id === current ? 'page' : undefined}
            onClick={() => onNavigate(item.id)}
          >
            <Icon name={item.icon} fill={item.id === current} />
            <span className="label">{item.label}</span>
            {item.badge && <span className="tag tag-honey">{item.badge}</span>}
          </button>
        ))}
      </nav>

      <div className="side-spacer" />

      <SyncCard />

      <button
        type="button"
        className="nav-link side-account"
        aria-current={current === accountId ? 'page' : undefined}
        onClick={() => onNavigate(accountId)}
      >
        <Hex size={32} background="var(--side-active)" color="var(--side-text)">
          <span style={{ fontSize: 12, fontWeight: 700 }}>{initials(usuario)}</span>
        </Hex>
        <span className="who">
          <span className="name" style={{ display: 'block', color: 'var(--side-text)' }}>
            {usuario}
          </span>
          <span className="side-muted">Cuenta de MIeL</span>
        </span>
      </button>
    </aside>
  )
}

/** Dos letras para el avatar: "lucia.fernandez" → "LF"; sin separador, las dos primeras. */
export function initials(usuario: string): string {
  const parts = usuario.split(/[.\s_-]+/).filter(Boolean)
  const letters = parts.length > 1 ? parts[0]![0]! + parts[1]![0]! : usuario.slice(0, 2)
  return letters.toUpperCase()
}
