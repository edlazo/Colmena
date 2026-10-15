import { SyncCard } from './SyncCard'
import { Icon, Logo } from './ui'

export interface NavItem<Id extends string> {
  id: Id
  label: string
  icon: string
  /** Insignia de miel con un número, por ejemplo 2 "por verificar". Solo se ve el número, para que entre al lado del nombre. */
  badge?: { count: number; label: string }
}

/** Barra lateral: secciones y estado de la sincronización. La cuenta está en la barra de arriba. */
export function Sidebar<Id extends string>({
  items,
  current,
  onNavigate
}: {
  items: NavItem<Id>[]
  current: Id
  onNavigate: (id: Id) => void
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
            {item.badge && item.badge.count > 0 && (
              <span className="tag tag-honey">
                <span aria-hidden="true">{item.badge.count}</span>
                <span className="sr-only">
                  {item.badge.count} {item.badge.label}
                </span>
              </span>
            )}
          </button>
        ))}
      </nav>

      <div className="side-spacer" />

      <SyncCard />
    </aside>
  )
}

/** Dos letras para el avatar: "lucia.fernandez" → "LF"; sin separador, las dos primeras. */
export function initials(usuario: string): string {
  const parts = usuario.split(/[.\s_-]+/).filter(Boolean)
  const letters = parts.length > 1 ? parts[0]![0]! + parts[1]![0]! : usuario.slice(0, 2)
  return letters.toUpperCase()
}
