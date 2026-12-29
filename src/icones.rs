//! Os ícones da Medusa (recursos/icones), desenhados no tamanho exato em que aparecem.

macro_rules! icones {
    ($($nome:ident = $arquivo:literal),* $(,)?) => {
        #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
        #[allow(dead_code)]
        pub enum Icone { $($nome),* }
        impl Icone {
            pub fn svg(self) -> &'static str {
                match self { $(Icone::$nome => include_str!(concat!("../recursos/icones/", $arquivo, ".svg"))),* }
            }
        }
    };
}

icones! {
    Alerta = "alert", AlertaCheio = "alert-fill", Apps = "apps", Arquivo = "archive", SetaBaixo = "arrow-down", SetaEsquerda = "arrow-left",
    SetaDireita = "arrow-right", Livro = "book", Calendario = "calendar", Visto = "check", VistoCirculo = "check-circle",
    Baixo = "chevron-down", Esquerda = "chevron-left", Direita = "chevron-right", Cima = "chevron-up", Relogio = "clock",
    SemNuvem = "cloud-offline", Nuvem = "cloud", Baixar = "download", Pasta = "file-directory", Filtro = "filter",
    Chama = "flame", Engrenagem = "gear", Grafico = "graph", CoracaoCheio = "heart-fill", Coracao = "heart",
    Historico = "history", Info = "info", Link = "link-external", Empresa = "organization", Lapis = "pencil",
    Pessoa = "person", Jogar = "play", Mais = "plus", Busca = "search", Pilha = "stack", Sincronizar = "sync",
    Joinha = "thumbsup", Ferramentas = "tools", Lixeira = "trash", Trofeu = "trophy", Enviar = "upload", Fechar = "x",
    FecharCirculo = "xcircle", Arquivinho = "file", Sino = "bell",
    Nativo = "l-badge-check", Proibido = "l-ban", Verificado = "l-circle-check", Tracejado = "l-circle-dashed",
    Jogavel = "l-circle-dot", Copias = "l-copy", Traco = "l-minus", Pausa = "l-pause", Quadrado = "l-square",
    Triangulo = "l-triangle-alert", Controle = "l-gamepad2", Grade = "l-layout-grid", Lista = "l-list", Disco = "l-hard-drive",
    Video = "video", Raio = "zap", Olho = "eye", OlhoFechado = "eye-closed", Cadeado = "lock", CadeadoAberto = "unlock",
    Chave = "key", Tarefas = "checklist", VistoCheio = "check-circle-fill", MaisCirculo = "plus-circle", Globo = "globe",
    Elo = "link", Casa = "home", Imagem = "image", Estrela = "star", EstrelaCheia = "star-fill", Escudo = "shield-check",
    Circulo = "circle", Pergunta = "question", SetaCima = "arrow-up", Linhas = "l-rows2",
    Alfinete = "pin", Remover = "no-entry", Github = "mark-github", Som = "unmute", ChaveDeBoca = "l-wrench",
    // Da tela cheia (Phosphor).
    PJogar = "p-play", PParar = "p-stop", PEngrenagem = "p-gear6", PAjustes = "p-gear", PArquivo = "p-file", PLupa = "p-lupa",
    PControle = "p-controle", PLivro = "p-livro", PTrofeu = "p-trofeu", PTrofeuCheio = "p-trofeu2", PBaixar = "p-baixar",
    PBaixarForte = "p-baixar2", PGrade = "p-grade", PBussola = "p-bussola", PSair = "p-sair", PPacote = "p-pacote",
    PMais = "p-mais", PMaisCirculo = "p-mais2", PCoracao = "p-coracao", PCoracaoCheio = "p-coracao2", PLixeira = "p-lixeira",
    PFecharCirculo = "p-x", PLista = "p-lista", PRelogio = "p-relogio", PPessoa = "p-pessoa", POrdem = "p-ordem",
    PFunil = "p-funil", PBaixo = "p-baixo", PCima = "p-cima", PDireita = "p-direita", PEsquerda = "p-esquerda",
    PCruz = "p-cruz", PCirculo = "p-circulo", PQuadrado = "p-quadrado", PTriangulo = "p-triangulo", PVisto = "p-visto",
    PPausa = "p-pausa", PApagar = "p-apagar", PLoja = "p-loja", PPasta = "p-pasta",
    PMedalha = "p-medalha", TrofeuDaConquista = "trofeu-da-conquista",
}
