//! O lançador de Recrutar, sem gpui: filtro, realce, campos copiados do último agente do projeto, nome sugerido e o
//! pedido que sai no `Enter`. Regras de `design/telas/recrutar.html` e de `docs/proposta/uso.md` (Recrutar).

use argos_core::tr;
use argos_core::trf;
use std::collections::BTreeSet;

/// Se o tipo pode ser recrutado nesta máquina.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Disponivel {
    Pronto,
    /// O adaptador não carrega: "Adaptador com erro · ver configuração".
    ComErro,
    /// O programa não está no PATH: "goose não encontrado · configurar".
    NaoEncontrado {
        programa: String,
    },
}

/// Um tipo de agente (um adaptador carregado).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TipoDeAgente {
    /// Id do adaptador, que é também o nome mostrado na linha ("codex").
    pub id: String,
    /// O adaptador declara ícone; sem ele, a inicial ocupa o lugar.
    pub tem_icone: bool,
    /// Terminal genérico (o shell): sem histórico, a linha diz "de fábrica" e o prompt "abre o shell".
    pub generico: bool,
    pub disponivel: Disponivel,
    /// Modelos que o adaptador declara (o primeiro é o padrão). Vazio: "modelo padrão do agente".
    pub modelos: Vec<String>,
    /// Esforços declarados (o primeiro é o padrão).
    pub esforcos: Vec<String>,
}

impl TipoDeAgente {
    pub fn new(id: &str) -> Self {
        Self {
            id: id.to_owned(),
            tem_icone: true,
            generico: false,
            disponivel: Disponivel::Pronto,
            modelos: Vec::new(),
            esforcos: Vec::new(),
        }
    }

    pub fn pronto(&self) -> bool {
        self.disponivel == Disponivel::Pronto
    }

    /// "gpt-5 · médio" com o padrão do adaptador, ou `None` quando ele não declara modelos.
    pub fn modelo_padrao(&self) -> Option<String> {
        let m = self.modelos.first()?;
        Some(match self.esforcos.first() {
            Some(e) => format!("{m} · {e}"),
            None => m.clone(),
        })
    }
}

/// Quando foi o último agente de um tipo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Quando {
    /// Hoje, com a hora ("13h40").
    Hoje(String),
    Ontem,
    /// Antes, com a data ("25/11").
    Dia(String),
}

/// Um agente que já rodou no projeto (o lançador copia dele).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AgenteAnterior {
    /// Tipo do agente.
    pub tipo: String,
    /// Nome do agente ("codex", "migra-db").
    pub nome: String,
    pub diretorio: String,
    /// "gpt-5 · médio".
    pub modelo: Option<String>,
    pub prompt: Option<String>,
    pub quando: Quando,
    /// Ordem no tempo: maior é mais recente.
    pub ordem: u64,
}

/// O que o lançador sabe ao abrir.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DadosDoLancador {
    /// Projeto do canvas enquadrado ("Hades-Core"); sem projeto, agentes avulsos.
    pub projeto: Option<String>,
    /// Pasta do projeto, sugerida quando não há o que copiar.
    pub pasta_do_projeto: String,
    /// Tipos na ordem do registro.
    pub tipos: Vec<TipoDeAgente>,
    /// Agentes que já rodaram neste projeto (vivos ou encerrados).
    pub anteriores: Vec<AgenteAnterior>,
    /// Nomes de agentes vivos (o nome sugerido não repete nenhum).
    pub nomes_vivos: BTreeSet<String>,
    /// O supervisor responde: sem ele nada nasce.
    pub supervisor_ligado: bool,
}

/// Os campos do realçado, na ordem do `Tab`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CampoDoLancador {
    Diretorio,
    Modelo,
    Prompt,
    Nome,
}

impl CampoDoLancador {
    pub const ORDEM: [CampoDoLancador; 4] = [
        CampoDoLancador::Diretorio,
        CampoDoLancador::Modelo,
        CampoDoLancador::Prompt,
        CampoDoLancador::Nome,
    ];

    pub fn rotulo(self) -> &'static str {
        match self {
            CampoDoLancador::Diretorio => tr("Directory", "Diretório"),
            CampoDoLancador::Modelo => tr("Model", "Modelo"),
            CampoDoLancador::Prompt => "Prompt",
            CampoDoLancador::Nome => tr("Name", "Nome"),
        }
    }

    fn proximo(self) -> CampoDoLancador {
        let i = Self::ORDEM.iter().position(|c| *c == self).unwrap_or(0);
        Self::ORDEM[(i + 1) % Self::ORDEM.len()]
    }
}

/// De onde vieram os campos do realçado.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Origem {
    /// O último agente do mesmo tipo no projeto: "Copiado de codex, recrutado às 13h40".
    MesmoTipo { nome: String, quando: Quando },
    /// O tipo nunca rodou aqui; diretório e prompt vêm do último agente do projeto.
    OutroTipo { nome: String, quando: Quando },
    /// Projeto sem agentes: pasta do projeto, modelo padrão, sem prompt.
    PrimeiraVez,
}

/// Os valores dos campos e de onde vieram.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Campos {
    pub diretorio: String,
    /// `None`: o adaptador não declara modelo ("modelo padrão do agente").
    pub modelo: Option<String>,
    /// O modelo veio do padrão do adaptador (nota "padrão do adaptador").
    pub modelo_padrao: bool,
    pub prompt: String,
    pub nome: String,
    /// O nome foi digitado pelo dono (não muda sozinho quando outro agente toma o sugerido).
    pub nome_editado: bool,
    pub origem: Origem,
}

/// O que sai no `Enter`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PedidoDeRecrutar {
    pub tipo: String,
    pub nome: String,
    pub diretorio: String,
    pub modelo: Option<String>,
    pub esforco: Option<String>,
    pub prompt: Option<String>,
    pub projeto: Option<String>,
}

/// Por que `Enter` não recruta agora (o lugar do botão diz).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Bloqueio {
    /// Nenhum tipo filtrado, ou o realçado indisponível.
    SemTipo,
    SupervisorDesligado,
    /// A pasta copiada não existe mais.
    DiretorioInexistente,
    NomeVazio,
}

/// Uma linha da lista filtrada.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinhaDoTipo {
    /// Índice em `DadosDoLancador::tipos`.
    pub tipo: usize,
    /// Trecho do id que casou com o filtro (bytes), sublinhado.
    pub trecho: Option<(usize, usize)>,
}

/// O lançador aberto.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lancador {
    pub dados: DadosDoLancador,
    pub filtro: String,
    /// Índice em [`Lancador::linhas`].
    pub realce: usize,
    /// Campo em edição (`Tab`); `None`: só a lista.
    pub editando: Option<CampoDoLancador>,
    pub campos: Option<Campos>,
    /// O diretório do campo não existe (conferido fora da thread de UI).
    pub diretorio_inexistente: bool,
    /// O nome sugerido acabou de mudar porque outro agente tomou o anterior (pisca uma vez).
    pub nome_mudou: bool,
}

impl Lancador {
    pub fn new(dados: DadosDoLancador) -> Self {
        let mut l = Self {
            dados,
            filtro: String::new(),
            realce: 0,
            editando: None,
            campos: None,
            diretorio_inexistente: false,
            nome_mudou: false,
        };
        l.realce = l.primeiro_pronto(0, 1).unwrap_or(0);
        l.preencher();
        l
    }

    /// O último agente de um tipo no projeto.
    pub fn ultimo_do_tipo(&self, tipo: &str) -> Option<&AgenteAnterior> {
        self.dados
            .anteriores
            .iter()
            .filter(|a| a.tipo == tipo)
            .max_by_key(|a| a.ordem)
    }

    fn ultimo_do_projeto(&self) -> Option<&AgenteAnterior> {
        self.dados.anteriores.iter().max_by_key(|a| a.ordem)
    }

    /// Tipos casados com o filtro: os usados neste projeto primeiro (o mais recente no topo), depois os outros na
    /// ordem do registro. O filtro casa um trecho do id, sem maiúsculas.
    pub fn linhas(&self) -> Vec<LinhaDoTipo> {
        let q = self.filtro.trim().to_lowercase();
        let mut v: Vec<(Option<u64>, usize, LinhaDoTipo)> = self
            .dados
            .tipos
            .iter()
            .enumerate()
            .filter_map(|(i, t)| {
                let trecho = if q.is_empty() {
                    None
                } else {
                    let p = t.id.to_lowercase().find(&q)?;
                    Some((p, p + q.len()))
                };
                let recencia = self.ultimo_do_tipo(&t.id).map(|a| a.ordem);
                Some((recencia, i, LinhaDoTipo { tipo: i, trecho }))
            })
            .collect();
        v.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
        v.into_iter().map(|(_, _, l)| l).collect()
    }

    /// "3 de 7" com filtro; "14 tipos" sem filtro quando a lista rola; nada no resto.
    pub fn contagem(&self) -> Option<String> {
        let total = self.dados.tipos.len();
        if self.filtro.trim().is_empty() {
            (total > LINHAS_VISIVEIS).then(|| trf!("{total} types", "{total} tipos"))
        } else {
            Some(trf!("{} of {total}", "{} de {total}", self.linhas().len()))
        }
    }

    pub fn tipo_realcado(&self) -> Option<&TipoDeAgente> {
        let l = self.linhas();
        l.get(self.realce).map(|l| &self.dados.tipos[l.tipo])
    }

    /// Texto da direita de cada linha: "último às 13h40", "último ontem", "último 25/11", "nunca neste projeto",
    /// "de fábrica".
    pub fn quando_do_tipo(&self, t: &TipoDeAgente) -> String {
        match self.ultimo_do_tipo(&t.id) {
            Some(a) => match &a.quando {
                Quando::Hoje(h) => trf!("last at {h}", "último às {h}"),
                Quando::Ontem => tr("last yesterday", "último ontem").to_owned(),
                Quando::Dia(d) => trf!("last {d}", "último {d}"),
            },
            None if t.generico => tr("built-in", "de fábrica").to_owned(),
            None => tr("never in this project", "nunca neste projeto").to_owned(),
        }
    }

    fn primeiro_pronto(&self, de: usize, passo: i32) -> Option<usize> {
        let linhas = self.linhas();
        let n = linhas.len() as i32;
        let mut i = de as i32;
        while (0..n).contains(&i) {
            if self.dados.tipos[linhas[i as usize].tipo].pronto() {
                return Some(i as usize);
            }
            i += passo;
        }
        None
    }

    /// O filtro mudou: o realce volta ao primeiro pronto e os campos trocam.
    pub fn filtrar(&mut self, filtro: &str) {
        if self.filtro == filtro {
            return;
        }
        self.filtro = filtro.to_owned();
        self.realce = self.primeiro_pronto(0, 1).unwrap_or(0);
        self.editando = None;
        self.preencher();
    }

    /// `↑` (-1) e `↓` (+1): passa pela lista pulando os indisponíveis; para nas pontas.
    pub fn mover(&mut self, passo: i32) {
        let n = self.linhas().len();
        if n == 0 {
            return;
        }
        let de = self.realce as i32 + passo.signum();
        if de < 0 || de >= n as i32 {
            return;
        }
        if let Some(i) = self.primeiro_pronto(de as usize, passo.signum()) {
            self.realce = i;
            self.editando = None;
            self.preencher();
        }
    }

    /// Realça o tipo da linha clicada (indisponível não realça).
    pub fn realcar(&mut self, linha: usize) {
        let linhas = self.linhas();
        if let Some(l) = linhas.get(linha)
            && self.dados.tipos[l.tipo].pronto()
            && linha != self.realce
        {
            self.realce = linha;
            self.editando = None;
            self.preencher();
        }
    }

    /// Nome sugerido: o id do tipo, com número só quando ele já existe entre os vivos ("codex-2").
    pub fn nome_sugerido(tipo: &str, vivos: &BTreeSet<String>) -> String {
        if !vivos.contains(tipo) {
            return tipo.to_owned();
        }
        (2..)
            .map(|n| format!("{tipo}-{n}"))
            .find(|n| !vivos.contains(n))
            .unwrap_or_else(|| tipo.to_owned())
    }

    /// Preenche os campos do realçado com o que o último agente do projeto usou.
    fn preencher(&mut self) {
        self.diretorio_inexistente = false;
        self.nome_mudou = false;
        let Some(tipo) = self.tipo_realcado().cloned() else {
            self.campos = None;
            return;
        };
        if !tipo.pronto() {
            self.campos = None;
            return;
        }
        let nome = Self::nome_sugerido(&tipo.id, &self.dados.nomes_vivos);
        let padrao = tipo.modelo_padrao();
        let campos = if let Some(a) = self.ultimo_do_tipo(&tipo.id) {
            Campos {
                diretorio: a.diretorio.clone(),
                modelo_padrao: a.modelo.is_none() && padrao.is_some(),
                modelo: a.modelo.clone().or(padrao),
                prompt: a.prompt.clone().unwrap_or_default(),
                nome,
                nome_editado: false,
                origem: Origem::MesmoTipo {
                    nome: a.nome.clone(),
                    quando: a.quando.clone(),
                },
            }
        } else if let Some(a) = self.ultimo_do_projeto() {
            Campos {
                diretorio: a.diretorio.clone(),
                modelo_padrao: padrao.is_some(),
                modelo: padrao,
                prompt: if tipo.generico {
                    String::new()
                } else {
                    a.prompt.clone().unwrap_or_default()
                },
                nome,
                nome_editado: false,
                origem: Origem::OutroTipo {
                    nome: a.nome.clone(),
                    quando: a.quando.clone(),
                },
            }
        } else {
            Campos {
                diretorio: self.dados.pasta_do_projeto.clone(),
                modelo_padrao: padrao.is_some(),
                modelo: padrao,
                prompt: String::new(),
                nome,
                nome_editado: false,
                origem: Origem::PrimeiraVez,
            }
        };
        self.campos = Some(campos);
    }

    /// Linha de baixo do realçado, que diz de onde vieram os campos.
    pub fn texto_da_origem(&self) -> Option<String> {
        let c = self.campos.as_ref()?;
        let hora = |q: &Quando| match q {
            Quando::Hoje(h) => trf!("at {h}", "às {h}"),
            Quando::Ontem => tr("yesterday", "ontem").to_owned(),
            Quando::Dia(d) => trf!("on {d}", "em {d}"),
        };
        Some(match &c.origem {
            Origem::MesmoTipo { nome, quando } => {
                trf!(
                    "Copied from {nome}, recruited {}",
                    "Copiado de {nome}, recrutado {}",
                    hora(quando)
                )
            }
            Origem::OutroTipo { nome, quando } => {
                trf!(
                    "Directory and prompt copied from {nome}, {}",
                    "Diretório e prompt copiados de {nome}, {}",
                    hora(quando)
                )
            }
            Origem::PrimeiraVez => tr(
                "First agent in this project: nothing to copy",
                "Primeiro agente neste projeto: nada para copiar",
            )
            .to_owned(),
        })
    }

    /// Texto do prompt quando vazio: o shell abre o shell; os outros abrem ociosos.
    pub fn prompt_vazio(&self) -> &'static str {
        match self.tipo_realcado() {
            Some(t) if t.generico => tr("No prompt: opens the shell", "Sem prompt: abre o shell"),
            _ => tr(
                "No prompt: the agent opens idle",
                "Sem prompt: o agente abre ocioso",
            ),
        }
    }

    /// `Tab`: entra nos campos na ordem diretório, modelo, prompt e nome. Com o diretório inexistente, vai direto
    /// a ele.
    pub fn tab(&mut self) {
        if self.campos.is_none() {
            return;
        }
        self.editando = Some(match self.editando {
            _ if self.diretorio_inexistente
                && self.editando != Some(CampoDoLancador::Diretorio) =>
            {
                CampoDoLancador::Diretorio
            }
            None => CampoDoLancador::Diretorio,
            Some(c) => c.proximo(),
        });
    }

    /// O dono mudou um campo.
    pub fn editar(&mut self, campo: CampoDoLancador, valor: &str) {
        let Some(c) = self.campos.as_mut() else {
            return;
        };
        match campo {
            CampoDoLancador::Diretorio => {
                if c.diretorio != valor {
                    c.diretorio = valor.to_owned();
                    self.diretorio_inexistente = false;
                }
            }
            CampoDoLancador::Modelo => {
                let v = valor.trim();
                c.modelo = (!v.is_empty()).then(|| v.to_owned());
                c.modelo_padrao = false;
            }
            CampoDoLancador::Prompt => c.prompt = valor.to_owned(),
            CampoDoLancador::Nome => {
                if c.nome != valor {
                    c.nome = valor.to_owned();
                    c.nome_editado = true;
                    self.nome_mudou = false;
                }
            }
        }
    }

    /// Resultado da conferência do diretório (feita fora da thread de UI) para o valor `diretorio`.
    pub fn diretorio_conferido(&mut self, diretorio: &str, existe: bool) {
        if self
            .campos
            .as_ref()
            .is_some_and(|c| c.diretorio == diretorio)
        {
            self.diretorio_inexistente = !existe;
        }
    }

    /// Os vivos mudaram com o lançador aberto. Se o nome sugerido foi tomado e o dono não o editou, passa ao
    /// próximo número e marca para piscar.
    pub fn vivos_mudaram(&mut self, vivos: BTreeSet<String>) {
        self.dados.nomes_vivos = vivos;
        let Some(tipo) = self.tipo_realcado().map(|t| t.id.clone()) else {
            return;
        };
        let vivos = &self.dados.nomes_vivos;
        if let Some(c) = self.campos.as_mut()
            && !c.nome_editado
            && vivos.contains(&c.nome)
        {
            c.nome = Self::nome_sugerido(&tipo, vivos);
            self.nome_mudou = true;
        }
    }

    /// O supervisor voltou ou caiu com o lançador aberto; o que foi digitado fica.
    pub fn supervisor(&mut self, ligado: bool) {
        self.dados.supervisor_ligado = ligado;
    }

    /// Por que `Enter` não recruta agora.
    pub fn bloqueio(&self) -> Option<Bloqueio> {
        let Some(c) = &self.campos else {
            return Some(Bloqueio::SemTipo);
        };
        if self.diretorio_inexistente {
            Some(Bloqueio::DiretorioInexistente)
        } else if c.nome.trim().is_empty() {
            Some(Bloqueio::NomeVazio)
        } else if !self.dados.supervisor_ligado {
            Some(Bloqueio::SupervisorDesligado)
        } else {
            None
        }
    }

    /// `Enter`: o pedido, se nada bloqueia.
    pub fn pedido(&self) -> Result<PedidoDeRecrutar, Bloqueio> {
        if let Some(b) = self.bloqueio() {
            return Err(b);
        }
        let tipo = self.tipo_realcado().ok_or(Bloqueio::SemTipo)?;
        let c = self.campos.as_ref().ok_or(Bloqueio::SemTipo)?;
        let (modelo, esforco) = match &c.modelo {
            Some(m) => match m.split_once(" · ") {
                Some((m, e)) => (Some(m.trim().to_owned()), Some(e.trim().to_owned())),
                None => (Some(m.trim().to_owned()), None),
            },
            None => (None, None),
        };
        let prompt = c.prompt.trim();
        Ok(PedidoDeRecrutar {
            tipo: tipo.id.clone(),
            nome: c.nome.trim().to_owned(),
            diretorio: c.diretorio.trim().to_owned(),
            modelo,
            esforco,
            prompt: (!prompt.is_empty()).then(|| c.prompt.clone()),
            projeto: self.dados.projeto.clone(),
        })
    }

    /// `Esc`: com filtro sem resultado, limpa o filtro (devolve `false`: o lançador fica). Senão, fecha.
    pub fn esc_fecha(&mut self) -> bool {
        if !self.filtro.is_empty() && self.linhas().is_empty() {
            self.filtrar("");
            false
        } else {
            true
        }
    }

    /// O botão "Recrutar codex-2".
    pub fn rotulo_do_botao(&self) -> String {
        match &self.campos {
            Some(c) if !c.nome.trim().is_empty() => {
                trf!("Recruit {}", "Recrutar {}", c.nome.trim())
            }
            _ => tr("Recruit", "Recrutar").to_owned(),
        }
    }
}

/// Linhas que cabem antes de a lista rolar.
pub const LINHAS_VISIVEIS: usize = 8;

/// Os tipos do lançador a partir do registro de adaptadores: o que não carrega fica desativado com o motivo, e o
/// que não tem o programa no PATH também.
pub fn tipos_do_registro(
    r: &argos_core::adaptador::Registro,
    sem_programa: &std::collections::BTreeSet<String>,
) -> Vec<TipoDeAgente> {
    r.entradas()
        .map(|e| {
            let mut t = TipoDeAgente::new(&e.id);
            match (&e.adaptador, &e.erro) {
                (Some(a), None) => {
                    t.tem_icone = a.identidade.icone.is_some();
                    t.generico = e.id == "shell";
                    t.modelos = a.iniciar.modelos.clone();
                    t.esforcos = a.iniciar.esforcos.clone();
                    if sem_programa.contains(&e.id) {
                        t.disponivel = Disponivel::NaoEncontrado {
                            programa: a.iniciar.programa.clone(),
                        };
                    }
                }
                _ => {
                    t.tem_icone = false;
                    t.disponivel = Disponivel::ComErro;
                }
            }
            t
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tipos_vem_do_registro_e_quem_falta_fica_desativado() {
        let r = argos_core::adaptador::Registro::de_fabrica();
        let sem: std::collections::BTreeSet<String> = ["goose".to_owned()].into();
        let t = tipos_do_registro(&r, &sem);
        let shell = t.iter().find(|x| x.id == "shell").unwrap();
        assert!(shell.generico);
        let cc = t.iter().find(|x| x.id == "claude-code").unwrap();
        assert_eq!(cc.modelos.first().map(String::as_str), Some("opus"));
        if let Some(g) = t.iter().find(|x| x.id == "goose") {
            assert!(matches!(g.disponivel, Disponivel::NaoEncontrado { .. }));
        }
    }

    fn tipo(id: &str) -> TipoDeAgente {
        let mut t = TipoDeAgente::new(id);
        t.modelos = vec!["padrao-de-".to_owned() + id];
        t
    }

    fn anterior(tipo: &str, nome: &str, ordem: u64) -> AgenteAnterior {
        AgenteAnterior {
            tipo: tipo.into(),
            nome: nome.into(),
            diretorio: "~/projetos/hades-core".into(),
            modelo: Some("gpt-5 · médio".into()),
            prompt: Some("Rode o bench".into()),
            quando: Quando::Hoje(format!("{}h00", 10 + ordem)),
            ordem,
        }
    }

    fn dados() -> DadosDoLancador {
        let mut shell = TipoDeAgente::new("shell");
        shell.generico = true;
        let mut opencode = tipo("opencode");
        opencode.disponivel = Disponivel::ComErro;
        let mut goose = tipo("goose");
        goose.disponivel = Disponivel::NaoEncontrado {
            programa: "goose".into(),
        };
        DadosDoLancador {
            projeto: Some("Hades-Core".into()),
            pasta_do_projeto: "~/projetos/hades-core".into(),
            tipos: vec![
                tipo("claude-code"),
                opencode,
                tipo("codex"),
                tipo("aider"),
                goose,
                shell,
            ],
            anteriores: vec![
                anterior("claude-code", "migra-db", 1),
                anterior("codex", "codex", 3),
            ],
            nomes_vivos: ["codex".to_owned()].into(),
            supervisor_ligado: true,
        }
    }

    #[test]
    fn usados_no_projeto_vem_primeiro_e_o_mais_recente_no_topo() {
        let l = Lancador::new(dados());
        let ids: Vec<_> = l
            .linhas()
            .iter()
            .map(|x| l.dados.tipos[x.tipo].id.clone())
            .collect();
        assert_eq!(
            ids,
            [
                "codex",
                "claude-code",
                "opencode",
                "aider",
                "goose",
                "shell"
            ]
        );
        assert_eq!(l.tipo_realcado().unwrap().id, "codex");
    }

    #[test]
    fn tres_teclas_recrutam_com_os_campos_do_ultimo_do_tipo() {
        let mut l = Lancador::new(dados());
        l.filtrar("co");
        assert_eq!(l.contagem().as_deref(), Some("3 de 6"));
        let p = l.pedido().unwrap();
        assert_eq!(p.tipo, "codex");
        assert_eq!(p.nome, "codex-2");
        assert_eq!(p.modelo.as_deref(), Some("gpt-5"));
        assert_eq!(p.esforco.as_deref(), Some("médio"));
        assert_eq!(p.prompt.as_deref(), Some("Rode o bench"));
        assert_eq!(
            l.texto_da_origem().as_deref(),
            Some("Copiado de codex, recrutado às 13h00")
        );
        assert_eq!(l.rotulo_do_botao(), "Recrutar codex-2");
    }

    #[test]
    fn filtro_marca_o_trecho_casado() {
        let mut l = Lancador::new(dados());
        l.filtrar("CO");
        let linhas = l.linhas();
        let cc = linhas
            .iter()
            .find(|x| l.dados.tipos[x.tipo].id == "claude-code")
            .unwrap();
        assert_eq!(cc.trecho, Some((7, 9)));
    }

    #[test]
    fn setas_pulam_os_indisponiveis_e_param_nas_pontas() {
        let mut l = Lancador::new(dados());
        l.mover(1);
        assert_eq!(l.tipo_realcado().unwrap().id, "claude-code");
        l.mover(1);
        assert_eq!(l.tipo_realcado().unwrap().id, "aider");
        l.mover(1);
        assert_eq!(l.tipo_realcado().unwrap().id, "shell");
        l.mover(1);
        assert_eq!(l.tipo_realcado().unwrap().id, "shell");
        l.mover(-1);
        assert_eq!(l.tipo_realcado().unwrap().id, "aider");
        l.realcar(1);
        assert_eq!(l.tipo_realcado().unwrap().id, "claude-code");
        l.realcar(2);
        assert_eq!(
            l.tipo_realcado().unwrap().id,
            "claude-code",
            "indisponível não realça"
        );
    }

    #[test]
    fn tipo_novo_no_projeto_copia_diretorio_e_prompt_do_ultimo() {
        let mut l = Lancador::new(dados());
        l.filtrar("ai");
        let c = l.campos.clone().unwrap();
        assert_eq!(c.modelo.as_deref(), Some("padrao-de-aider"));
        assert!(c.modelo_padrao);
        assert_eq!(c.prompt, "Rode o bench");
        assert_eq!(
            l.texto_da_origem().as_deref(),
            Some("Diretório e prompt copiados de codex, às 13h00")
        );
        assert_eq!(
            l.quando_do_tipo(l.tipo_realcado().unwrap()),
            "nunca neste projeto"
        );
    }

    #[test]
    fn primeira_vez_no_projeto_usa_a_pasta_e_o_padrao() {
        let mut d = dados();
        d.anteriores.clear();
        d.pasta_do_projeto = "~/projetos/hades-ui".into();
        let l = Lancador::new(d);
        let c = l.campos.clone().unwrap();
        assert_eq!(c.diretorio, "~/projetos/hades-ui");
        assert_eq!(c.prompt, "");
        assert_eq!(c.nome, "claude-code");
        assert_eq!(
            l.texto_da_origem().as_deref(),
            Some("Primeiro agente neste projeto: nada para copiar")
        );
        assert_eq!(l.pedido().unwrap().prompt, None);
    }

    #[test]
    fn shell_diz_de_fabrica_e_abre_o_shell() {
        let mut l = Lancador::new(dados());
        l.filtrar("sh");
        let t = l.tipo_realcado().unwrap().clone();
        assert_eq!(l.quando_do_tipo(&t), "de fábrica");
        assert_eq!(l.prompt_vazio(), "Sem prompt: abre o shell");
        assert_eq!(l.campos.as_ref().unwrap().modelo, None);
    }

    #[test]
    fn esc_limpa_filtro_sem_resultado_e_depois_fecha() {
        let mut l = Lancador::new(dados());
        l.filtrar("zx");
        assert_eq!(l.contagem().as_deref(), Some("0 de 6"));
        assert_eq!(l.pedido(), Err(Bloqueio::SemTipo));
        assert!(!l.esc_fecha());
        assert_eq!(l.filtro, "");
        assert!(l.esc_fecha());
    }

    #[test]
    fn tab_percorre_os_campos_e_diretorio_inexistente_bloqueia() {
        let mut l = Lancador::new(dados());
        l.tab();
        assert_eq!(l.editando, Some(CampoDoLancador::Diretorio));
        l.tab();
        l.tab();
        assert_eq!(l.editando, Some(CampoDoLancador::Prompt));
        l.tab();
        l.tab();
        assert_eq!(l.editando, Some(CampoDoLancador::Diretorio));
        l.editando = Some(CampoDoLancador::Modelo);
        l.diretorio_conferido("~/projetos/hades-core", false);
        assert_eq!(l.pedido(), Err(Bloqueio::DiretorioInexistente));
        l.tab();
        assert_eq!(l.editando, Some(CampoDoLancador::Diretorio));
        l.editar(CampoDoLancador::Diretorio, "~/outro");
        assert!(l.pedido().is_ok());
        // Resposta atrasada de um valor antigo não vale.
        l.diretorio_conferido("~/projetos/hades-core", false);
        assert!(l.pedido().is_ok());
    }

    #[test]
    fn nome_tomado_com_o_lancador_aberto_passa_ao_proximo_e_pisca() {
        let mut l = Lancador::new(dados());
        assert_eq!(l.campos.as_ref().unwrap().nome, "codex-2");
        l.vivos_mudaram(["codex".to_owned(), "codex-2".to_owned()].into());
        assert_eq!(l.campos.as_ref().unwrap().nome, "codex-3");
        assert!(l.nome_mudou);
        l.editar(CampoDoLancador::Nome, "meu");
        l.vivos_mudaram(["meu".to_owned()].into());
        assert_eq!(l.campos.as_ref().unwrap().nome, "meu");
    }

    #[test]
    fn sem_supervisor_nada_nasce_e_o_texto_fica() {
        let mut l = Lancador::new(dados());
        l.editar(CampoDoLancador::Prompt, "texto");
        l.supervisor(false);
        assert_eq!(l.pedido(), Err(Bloqueio::SupervisorDesligado));
        l.supervisor(true);
        assert_eq!(l.pedido().unwrap().prompt.as_deref(), Some("texto"));
    }

    #[test]
    fn muitos_tipos_mostram_a_contagem_sem_filtro() {
        let mut d = dados();
        d.tipos = (0..14).map(|i| tipo(&format!("t{i}"))).collect();
        let l = Lancador::new(d);
        assert_eq!(l.contagem().as_deref(), Some("14 tipos"));
    }
}
