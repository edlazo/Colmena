import { useEffect, useState, type ReactNode } from 'react'
import type { ElementoDeMaterial } from '../../shared/material'
import { useToast } from './Toasts'
import { Hex, Icon } from './ui'
import { ipcMessage } from './view/ipc'
import { downloadTag, folderCounts, itemKind, itemMeta, materiaHead } from './view/material'

/** Un elemento se nombra por su comisión y su número. */
interface Abierto {
  comisionId: string
  elemento: ElementoDeMaterial
}

/**
 * Pide algo del material y lo vuelve a pedir cada vez que cambia. `undefined` mientras carga.
 * Si un pedido se cruza con otro más nuevo, gana el más nuevo aunque llegue antes.
 */
function useMaterial<T>(load: () => Promise<T>, key: string): T | undefined {
  const [value, setValue] = useState<T | undefined>(undefined)
  useEffect(() => {
    let active = true
    let last = 0
    const run = () => {
      const n = ++last
      void load().then((v) => active && n === last && setValue(v))
    }
    const unsubscribe = window.app.material.onChange(run)
    run()
    return () => {
      active = false
      unsubscribe()
    }
  }, [key])
  return value
}

/** Los PDF y las imágenes van al visor; el resto lo abre el proceso principal con su programa o en el navegador. */
function useOpener() {
  const toast = useToast()
  const [viewing, setViewing] = useState<Abierto | null>(null)
  const open = (comisionId: string, e: ElementoDeMaterial) => {
    if (itemKind(e.formato).visor) return setViewing({ comisionId, elemento: e })
    window.app.material.open(comisionId, e.id).then(
      (r) => r.en === 'error' && toast({ tone: 'error', text: r.motivo }),
      (err) => toast({ tone: 'error', text: ipcMessage(err) })
    )
  }
  const retry = (comisionId: string, e: ElementoDeMaterial) =>
    window.app.material.downloadNow(comisionId, e.id).catch((err) => toast({ tone: 'error', text: ipcMessage(err) }))
  return { viewing, open, retry, close: () => setViewing(null) }
}

function EmptyState({ icon, title, children, action }: { icon: string; title: string; children: ReactNode; action?: ReactNode }) {
  return (
    <div className="mat-empty">
      <Hex size={52} background="var(--neutral-soft)" color="var(--text-2)">
        <Icon name={icon} size={26} />
      </Hex>
      <h3>{title}</h3>
      <p className="hint">{children}</p>
      {action}
    </div>
  )
}

/** La barra de la entrega: con un porcentaje, o corriendo mientras no se sabe cuánto falta. */
function Bar({ value, label, width }: { value: number | null; label: string; width?: number }) {
  return (
    <div
      className={value === null ? 'delivery-bar delivery-bar-busy' : 'delivery-bar'}
      style={width ? { width } : undefined}
      role="progressbar"
      aria-label={label}
      aria-valuenow={value ?? undefined}
      aria-valuemin={0}
      aria-valuemax={100}
    >
      <div className={value === null ? 'delivery-bar-run' : 'delivery-bar-fill'} style={value === null ? undefined : { width: `${value}%` }} />
    </div>
  )
}

/** Un archivo, link o video, con su estado. `path` es la materia, carpeta y sección, para los resultados de búsqueda. */
function ItemRow({ e, path, onOpen, onRetry }: { e: ElementoDeMaterial; path?: string[]; onOpen: () => void; onRetry: () => void }) {
  const tag = downloadTag(e)
  return (
    <li className={e.sinVer ? 'mat-item mat-unseen' : 'mat-item'}>
      <span className="mat-type">
        <Icon name={itemKind(e.formato).icon} />
      </span>
      <div className="row-main">
        <span>
          <button type="button" className="row-title" onClick={onOpen}>
            {e.nombre}
          </button>
          {e.sinVer && <span className="tag tag-honey mat-seen">Sin ver</span>}
        </span>
        {e.descripcion && <span className="hint">{e.descripcion}</span>}
        {path && (
          <span className="mat-path">
            {path.map((p, i) => (
              <span key={i}>
                {i > 0 && <Icon name="chevron_right" size={14} />}
                {p}
              </span>
            ))}
          </span>
        )}
        <span className="mat-meta">
          {/obligatoria/i.test(e.lectura) && <span className="tag tag-info">Obligatoria</span>}
          {itemMeta(e)}
        </span>
      </div>
      <div className="mat-state">
        <span className={`tag tag-${tag.tone}`}>
          <Icon name={tag.icon} />
          {tag.label}
        </span>
        {e.estado === 'bajando' && <Bar value={null} label={`Bajando ${e.nombre}`} width={96} />}
        {e.estado === 'no-se-pudo' && (
          <>
            <span className="hint">{e.motivo ?? 'Se reintenta en la próxima vuelta.'}</span>
            <button type="button" className="text-link" onClick={onRetry}>
              Bajar ahora
            </button>
          </>
        )}
      </div>
    </li>
  )
}

/** La pestaña Material de una materia: carpetas plegables y secciones, como en MIeL y en el mismo orden. */
export function MaterialTab({ materiaId }: { materiaId: string }) {
  const m = useMaterial(() => window.app.material.get(materiaId), materiaId)
  const opener = useOpener()
  if (m === undefined) return null
  if (m === null)
    return (
      <EmptyState icon="folder_off" title="Esta materia ya no está en MIeL">
        Su material deja de actualizarse. Se borra de la PC cuando la materia ya no figura en la página principal de MIeL.
      </EmptyState>
    )

  if (m.leidoEl === null)
    return (
      <EmptyState
        icon="schedule"
        title="Todavía no se leyó el material"
        action={
          <button type="button" className="btn btn-secondary" onClick={() => void window.app.miel.open(`/contenido/archivos/comision/${materiaId}`)}>
            <Icon name="open_in_new" />
            Abrir en MIeL
          </button>
        }
      >
        Se lee en la próxima vuelta. Mientras tanto, está en MIeL.
      </EmptyState>
    )
  if (m.carpetas.length === 0)
    return (
      <EmptyState icon="folder_off" title="Esta materia no tiene material en MIeL">
        La lista se lee una vez por día. Si la cátedra sube algo, aparece acá.
      </EmptyState>
    )

  const head = materiaHead(m)
  return (
    <>
      {opener.viewing && <Viewer abierto={opener.viewing} onBack={opener.close} />}
      <div hidden={opener.viewing !== null}>
        <div className="mat-head">
          <p className="hint">
            {m.carpetas.length} {m.carpetas.length === 1 ? 'carpeta' : 'carpetas'}, igual que en MIeL y en el mismo orden.
          </p>
          {head && (
            <div className="mat-head-bar">
              <span className="hint">{head.texto}</span>
              {head.porcentaje !== null && <Bar value={head.porcentaje} label="Material de la materia bajado" width={120} />}
            </div>
          )}
        </div>
        {m.carpetas.map((c, i) => {
          const counts = folderCounts(c)
          return (
            <details key={i} className="mat-folder">
              <summary>
                <Icon name="chevron_right" />
                <Icon name="folder" fill style={{ color: 'var(--brand)' }} />
                <span className="mat-folder-name">{c.nombre}</span>
                <span className="hint">{counts.elementos === 1 ? '1 elemento' : `${counts.elementos} elementos`}</span>
                {counts.sinVer > 0 && <span className="tag tag-honey">{counts.sinVer} sin ver</span>}
              </summary>
              {c.descripcion && <p className="hint mat-folder-desc">{c.descripcion}</p>}
              {c.secciones.map((s, j) => (
                <section key={j} aria-label={s.nombre}>
                  <h4 className="mat-section">{s.nombre}</h4>
                  {s.descripcion && <p className="hint mat-folder-desc">{s.descripcion}</p>}
                  <ul className="rows">
                    {s.elementos.map((e) => (
                      <ItemRow key={e.id} e={e} onOpen={() => opener.open(materiaId, e)} onRetry={() => void opener.retry(materiaId, e)} />
                    ))}
                  </ul>
                </section>
              ))}
            </details>
          )
        })}
        <p className="hint mat-foot">
          Los PDF y las imágenes se ven en Colmena; el resto se abre con su programa de Windows, y los links y videos en el navegador. “Sin ver” se va al abrirlo desde
          Colmena.
        </p>
      </div>
    </>
  )
}

/** El visor de PDF e imágenes. El PDF lo muestra el visor que ya trae Electron. */
function Viewer({ abierto, onBack }: { abierto: Abierto; onBack: () => void }) {
  const { comisionId, elemento: item } = abierto
  const toast = useToast()
  const [src, setSrc] = useState<string | null>(null)
  const [failed, setFailed] = useState<string | null>(null)

  useEffect(() => {
    let active = true
    window.app.material.open(comisionId, item.id).then(
      (r) => {
        if (!active) return
        if (r.en === 'visor') setSrc(r.url)
        else if (r.en === 'error') setFailed(r.motivo)
        else onBack()
      },
      (err) => active && setFailed(ipcMessage(err))
    )
    return () => {
      active = false
    }
  }, [comisionId, item.id])

  const outside = (action: Promise<void>) => void action.catch((err) => toast({ tone: 'error', text: ipcMessage(err) }))

  return (
    <section className="panel mat-viewer" aria-labelledby="visor">
      <div className="mat-viewer-bar">
        <button type="button" className="btn btn-ghost" onClick={onBack}>
          <Icon name="arrow_back" />
          Volver
        </button>
        <div className="row-main">
          <h2 id="visor" className="section-title">
            {item.nombre}
          </h2>
          <span className="hint">{itemMeta(item)}</span>
        </div>
        <div className="actions">
          <button type="button" className="btn btn-secondary" disabled={!src} onClick={() => outside(window.app.material.openOutside(comisionId, item.id))}>
            <Icon name="open_in_new" />
            Abrir con Windows
          </button>
          <button type="button" className="btn btn-secondary" disabled={!src} onClick={() => outside(window.app.material.showInFolder(comisionId, item.id))}>
            <Icon name="folder_open" />
            Mostrar en la carpeta
          </button>
        </div>
      </div>
      <div className={src && failed === null ? 'mat-viewer-body mat-viewer-media' : 'mat-viewer-body'}>
        {failed !== null ? (
          <EmptyState icon="cloud_off" title="No se pudo abrir este archivo">
            {failed}
          </EmptyState>
        ) : !src ? (
          <div className="mat-empty" role="status">
            <Hex size={52} background="var(--info-soft)" color="var(--info)">
              <Icon name="downloading" size={26} />
            </Hex>
            <h3>Abriendo {item.nombre}</h3>
            <p className="hint">Si todavía no se bajó, se baja ahora. Se abre apenas termine.</p>
            <Bar value={null} label={`Abriendo ${item.nombre}`} width={240} />
          </div>
        ) : item.formato === 'pdf' ? (
          <iframe className="mat-pdf" src={src} title={item.nombre} />
        ) : (
          <img className="mat-image" src={src} alt={item.nombre} />
        )}
      </div>
    </section>
  )
}
