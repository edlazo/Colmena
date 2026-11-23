//! Lectura de HTML con las mismas reglas que un navegador, como `src/core/miel/html.ts`. Las páginas de
//! MIeL tienen etiquetas sin cerrar: html5ever las repara igual que Chrome (y que parse5).

use scraper::{ElementRef, Html, Node, Selector};

pub fn leer(html: &str) -> Html {
    Html::parse_document(html)
}

fn selector(css: &str) -> Selector {
    Selector::parse(css).unwrap_or_else(|_| panic!("selector inválido: {css}"))
}

/// Los elementos de adentro de `raiz` que coinciden con `css`, en el orden de la página.
pub fn todos<'a>(css: &str, raiz: ElementRef<'a>) -> Vec<ElementRef<'a>> {
    raiz.select(&selector(css)).collect()
}

pub fn primero<'a>(css: &str, raiz: ElementRef<'a>) -> Option<ElementRef<'a>> {
    raiz.select(&selector(css)).next()
}

pub fn atributo<'a>(elemento: Option<ElementRef<'a>>, nombre: &str) -> Option<&'a str> {
    elemento?.value().attr(nombre)
}

/// Como `\s` de JavaScript: los espacios de Unicode más el BOM, que Rust no cuenta como espacio.
fn es_espacio(c: char) -> bool {
    c.is_whitespace() || c == '\u{feff}'
}

/// Reduce los espacios y saltos de línea a un espacio y saca los de las puntas.
pub fn compactar(texto: &str) -> String {
    texto.split(es_espacio).filter(|parte| !parte.is_empty()).collect::<Vec<_>>().join(" ")
}

/// Texto visible de un elemento, con los espacios reducidos a uno.
pub fn texto(elemento: Option<ElementRef>) -> String {
    elemento.map_or_else(String::new, |e| texto_de(e.children()))
}

/// Texto visible de varios nodos, con los espacios reducidos a uno.
pub fn texto_de<'a>(nodos: impl Iterator<Item = ego_tree::NodeRef<'a, Node>>) -> String {
    let mut juntado = String::new();
    juntar(nodos, &mut juntado);
    compactar(&juntado)
}

/// Junta el texto de los nodos. Se saltean los íconos de Material Icons: se dibujan con una palabra
/// (por ejemplo "school") que no es parte del contenido.
fn juntar<'a>(nodos: impl Iterator<Item = ego_tree::NodeRef<'a, Node>>, salida: &mut String) {
    for nodo in nodos {
        match nodo.value() {
            Node::Text(texto) => salida.push_str(texto),
            Node::Element(elemento) => {
                if elemento.classes().any(|clase| clase == "material-icons") {
                    continue;
                }
                juntar(nodo.children(), salida);
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn el_texto_reduce_los_espacios_y_saltea_los_iconos() {
        let pagina = leer("<div id='a'> Hola\n\t <b>mundo</b>&nbsp;<i class='material-icons'>school</i> ! </div>");
        assert_eq!(texto(primero("#a", pagina.root_element())), "Hola mundo !");
    }

    #[test]
    fn sin_elemento_no_hay_texto() {
        assert_eq!(texto(None), "");
    }

    #[test]
    fn repara_las_etiquetas_sin_cerrar_como_un_navegador() {
        let pagina = leer("<table><tr><td>uno<td>dos</table>");
        let celdas: Vec<String> = todos("td", pagina.root_element()).into_iter().map(|c| texto(Some(c))).collect();
        assert_eq!(celdas, ["uno", "dos"]);
    }

    #[test]
    fn compacta_como_el_espacio_de_javascript() {
        assert_eq!(compactar("\u{feff} a \u{a0}\u{2003} b\n"), "a b");
    }
}
