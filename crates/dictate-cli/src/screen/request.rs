// SPDX-License-Identifier: AGPL-3.0-only

pub(crate) fn mentions_action(request: &str, cues: &[&str]) -> bool {
    if crate::desktop::negated(request) {
        return false;
    }
    let text = crate::desktop::normalize(request);
    let padded = format!(" {text} ");
    cues.iter().any(|cue| padded.contains(&format!(" {cue} ")))
}

pub fn click_requested(request: &str) -> bool {
    mentions_action(
        request,
        &[
            "click",
            "clica",
            "clicar",
            "clique",
            "cliques",
            "carrega",
            "carregar",
            "toca",
            "tocar",
            "tap",
            "pressiona",
            "pressionar",
            "premir",
            "prime",
            "double click",
            "duplo clique",
            "right click",
            "botao direito",
        ],
    )
}

pub fn drag_requested(request: &str) -> bool {
    mentions_action(
        request,
        &[
            "drag",
            "dragging",
            "arrasta",
            "arrastar",
            "puxa",
            "puxar",
            "draw",
            "draws",
            "drawing",
            "desenha",
            "desenhar",
            "desenho",
            "trace",
            "traca",
            "tracar",
            "traco",
            "risca",
            "riscar",
            "pinta",
            "pintar",
            "circulo",
            "circle",
            "quadrado",
            "square",
            "retangulo",
            "rectangle",
            "forma",
            "shape",
            "linha",
            "line",
            "seleciona",
            "selecionar",
            "select",
            "move",
            "mover",
            "redimensiona",
            "redimensionar",
            "resize",
        ],
    )
}

pub fn clear_requested(request: &str) -> bool {
    mentions_action(
        request,
        &[
            "clear",
            "erase",
            "delete",
            "replace",
            "overwrite",
            "apaga",
            "apagar",
            "apague",
            "limpa",
            "limpar",
            "limpe",
            "esvazia",
            "esvaziar",
            "esvazie",
            "substitui",
            "substituir",
            "reescreve",
            "reescrever",
        ],
    )
}

pub fn navigate_requested(request: &str) -> bool {
    mentions_action(
        request,
        &[
            "pesquisa",
            "pesquisar",
            "pesquise",
            "procura",
            "procurar",
            "procure",
            "busca",
            "buscar",
            "busque",
            "search",
            "abre",
            "abrir",
            "abra",
            "open",
            "vai",
            "ir",
            "va",
            "go",
            "entra",
            "entrar",
            "entre",
            "enter",
            "visita",
            "visitar",
            "navega",
            "navegar",
            "acede",
            "aceder",
        ],
    )
}
