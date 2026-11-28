//! Os seis adaptadores de fábrica, embutidos no binário. O dono edita uma cópia na própria pasta, sem recompilar.

/// Nome do arquivo e conteúdo. O nome é o `id` mais `.toml`, como o dono teria na pasta dele.
pub const ADAPTADORES_DE_FABRICA: &[(&str, &str)] = &[
    ("claude-code.toml", include_str!("../../adapters/claude-code.toml")),
    ("codex.toml", include_str!("../../adapters/codex.toml")),
    ("gemini-cli.toml", include_str!("../../adapters/gemini-cli.toml")),
    ("opencode.toml", include_str!("../../adapters/opencode.toml")),
    ("agy.toml", include_str!("../../adapters/agy.toml")),
    ("shell.toml", include_str!("../../adapters/shell.toml")),
];

/// Como o erro de um embutido cita o arquivo, para não se confundir com o do dono.
pub fn rotulo_da_fabrica(arquivo: &str) -> String {
    format!("fábrica:{arquivo}")
}
