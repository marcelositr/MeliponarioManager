# Changelog

Todas as mudanças relevantes do MeliponarioManager são registradas neste arquivo.

O formato segue os princípios do [Keep a Changelog](https://keepachangelog.com/) e o projeto utiliza Semantic Versioning na série experimental `0.x`.

## [Unreleased]

## [0.9.0] - 2026-12-31

### Changed

- Fechamento da auditoria profunda (Fase 6): testes comportamentais das libs do frontend (navegação, apresentação, relatórios e APIs com IPC simulado) e descoberta automática de testes e de workflows, sem listas manuais para esquecer arquivo novo.
- Toolchain com fonte única: `rust-toolchain.toml` manda na versão Rust (workflows leem dele), Node 22 declarado em `.nvmrc`/`engines`, ranges de dependência estreitados nos manifests sem mudar as versões resolvidas nos lockfiles, e decisão consciente de manter a edition Rust 2021 registrada na arquitetura.
- CI e distribuição (patch de workflows): backend exercitado também no Windows em PR e semanalmente com imagem pinada, piso de audit mais alto (`npm audit --audit-level=moderate`, `cargo audit --deny unsound --deny yanked`) e `SHA256SUMS` publicado junto aos bundles.
- Dependências atualizadas em rodada completa: Tauri 2.13.1 com `@tauri-apps/api` 2.13.0, `@tauri-apps/cli` 2.13.1 e plugin-dialog 2.9.0 nos dois lados (JS e Rust), Vite 8.4.6, TypeScript 7.1.2, React 19.3.1, sqlx 0.9.1 e tokio 1.54.2, além das actions do CI.
- Dependabot passa a rodar mensalmente, com grupos apenas de minor/patch, limite de 2 PRs abertos por ecossistema e updates major individuais.
- Estabilidade do smoke WebDriver desktop na `main` reforçada.

### Security

- `cookie` 0.18.3 e `vite` corrigidos, e transitivas com advisory RustSec atualizadas (`ctutils`, `libsqlite3-sys`, `rustix`, `url`, `zbus`/`zvariant`, `serde_json`, `tokio`); audits npm e RustSec verdes.

### Fixed

- Frontend endurecido (auditoria, Fase 5): reloads por colônia sequenciados (troca rápida não mostra histórico da colônia errada), erro distinto de lista vazia, Agenda sem duplicar tarefa quando só o refresh falha, seletores de arquivo com busy e proteção contra clique duplo, refresh global parcial e sequenciado, relatórios com filtros congelados e período validado, Dashboard parcial com retry, validação de formulário (limites, espaços, números finitos, datas cruzadas), ErrorBoundary com recuperação, acessibilidade pontual (alertas, loaders, cabeçalhos de tabela, contexto em ações, fonte mínima) e preferências locais tolerantes a storage bloqueado.
- Erros estruturados e limpeza de superfície (auditoria, Fase 5): comandos IPC devolvem erro com código estável (`validation`, `not_found`, `database`, `operation`, `legacy_confirmation_required`) e mensagem pública em português; a interface traduz pelo código e nunca exibe texto cru de erro, sem vazar caminho interno. Helpers de data/hora e labels de domínio deduplicados em módulo compartilhado. Comandos sem interface removidos do IPC (`get_task`, `generate_management_report`, `list_colony_documents`, `get_movement_traceability`) junto dos exports mortos do frontend.
- Segurança de superfície (auditoria, Fase 4): anexo executável pode ser importado, mas não é aberto diretamente pelo app (bloqueio por extensão e por conteúdo, com aviso e caminho pelo "Mostrar no local"); restauração e exclusões definitivas exigem confirmação explícita validada no backend; exportação CSV não segue symlink nem sobrescreve arquivo existente.
- Mídia com teto e conferência real: foto até 25 MiB com magic bytes conferidos (JPG/PNG/WebP), anexo até 50 MiB, tamanho gravado conferido após a cópia, caminho canonicalizado com contenção na área gerenciada (symlink não escapa), preview com leitura limitada e varredura na abertura removendo tombstones `.deleting-*` e arquivos órfãos de crash.
- Exportações consistentes: JSON portátil lido em uma única transação de leitura, nome de export sem colisão (nunca trunca o anterior) e proteção anti-fórmula do CSV também nas células de data.
- Backend endurecido (auditoria, Fase 3): pool SQLite explícito (WAL, `busy_timeout` de 5 s, pool pequeno), escritas ler-checar-escrever com `BEGIN IMMEDIATE` e índices únicos sobre nome normalizado de meliponário/espécie (migration 0018; duplicata pré-existente gera erro claro sem alterar dados).
- Relógio único local: defaults e fallbacks não misturam mais UTC com horário local — manejo no mesmo dia da entrada da colônia não é mais rejeitado como anterior.
- Domínio: fatos no futuro (inspeção, alimentação, produção, manutenção, divisão, movimentação, evento, ciclo de vida, retorno de transporte e correções) são bloqueados no backend, sem tolerância; colônia-mãe validada por meliponário, espécie e idade; conflito de código na transferência interna é case-insensitive; documento em movimentação anulada e foto em inspeção anulada são recusados; referência de documento anulado pode ser recadastrada.
- Limites de tamanho de texto (500 caracteres em campo curto, 4000 em notas/motivos) e paginação em todas as listagens (`limit`/`offset` opcionais, padrão generoso de 1000).
- Exclusão de meliponário/caixa/colônia com apenas tarefas ou anexos vinculados devolve mensagem orientativa (arquivar/aposentar/ciclo de vida) em vez de erro genérico.
- Agenda: reconciliação em uma única transação, sem reescrever `updated_at` quando nada muda e sem rodar dentro de comandos de leitura.
- I/O pesado de backup, restauração, exportação, CSV e diagnóstico fora das threads async; retenção interna de backups (5), backups de segurança pré-restauração (3) e exports (10); nomes de export com sufixo único.
- Erros de sistema operacional sempre mascarados ao frontend; caminho do banco com `?`, `#` ou `%` abre o arquivo certo; entrada de data com UTF-8 multibyte é erro de validação, nunca crash.
- Restauração crash-safe: conjunto staged publicado por rename com journal de fases retomável, revalidação antes da troca, isolamento de conjunto adulterado e rollback mantido até o banco restaurado abrir e migrar (com recuperação automática do estado anterior se ele não abrir).
- WAL/SHM movem junto com o banco na troca e o backup de segurança pré-restauração usa `VACUUM INTO`, sem perder transações pendentes.
- Backup completo como snapshot consistente banco×mídia: trava de mutação de mídia durante a cópia, montagem em diretório temporário, manifest por último com SHA-256 do banco e validação das referências do banco contra o manifest antes de publicar.
- Backup sem manifest tratado como legado/incompleto: restauração só com confirmação explícita do usuário; restauração só de banco não mistura a mídia atual.
- Validação do banco restaurado completa: `foreign_key_check`, tabelas/colunas da versão declarada, histórico de migrations contíguo e identificadores seguros para caminho.
- Snapshot automático pré-migration, erro claro para banco criado por versão mais nova e single-instance (segunda abertura só foca a janela).

## [0.8.1] - 2026-09-01

### Added

- Dependabot semanal para dependências npm, Cargo e GitHub Actions.
- Política de segurança, canal de relato responsável e guia de operação do repositório no GitHub.
- Índice oficial da documentação e visão consolidada da arquitetura da aplicação.
- Regressões comportamentais com Promises reais para mutação/refresh e para concorrência de loaders assíncronos.
- Regressões temporais que fixam a semântica histórica de reversões sem reescrever intervalos passados.
- Teste de exportação CSV que grava e relê um arquivo físico, incluindo escaping e neutralização de fórmulas.
- Navegação de teclado nas abas de relatórios com setas, Home e End, coberta por teste focal.

### Changed

- Versiona `package-lock.json` e `src-tauri/Cargo.lock` para tornar a resolução de dependências reproduzível.
- CI e pipeline de bundles passam a usar `npm ci`; validações Cargo passam a exigir o lockfile com `--locked`.
- CI recebe permissões mínimas, cancelamento de execuções obsoletas e gatilho de Pull Request limitado à branch `main`.
- Validação de branches e Pull Requests fica focada em build/testes rápidos, enquanto a `main` recebe uma validação completa separada com build Tauri desktop.
- Checkout dos workflows deixa de persistir credenciais no workspace dos jobs.
- GitHub Actions de checkout, Node.js e upload de artefatos são atualizadas para a série `v7`.
- TypeScript é atualizado de `6.0.3` para `7.0.2`.
- `sha2` é atualizado de `0.10.9` para `0.11.0`.
- Documentação técnica e operacional é reorganizada para separar comportamento atual, políticas, roadmap e histórico de releases.
- Escritas de fatos e reconciliação da Agenda passam a compartilhar transação nos fluxos críticos.
- Agenda derivada passa a acompanhar ocupação, caixa, meliponário e disponibilidade operacionais atuais após lifecycle, movimentações, arquivamento e reversões.
- Identidade cadastral usa a mesma normalização entre criação, edição e importação, preservando colisões legadas que não sejam alteradas.
- Loaders frágeis adotam a regra “última requisição vence”, impedindo resposta obsoleta de substituir contexto recente.
- Meliponários arquivados deixam de participar dos alertas operacionais atuais sem perda de histórico.
- Timeline carrega estados administrativos em lote, removendo o padrão N+1 de decoração por item.
- Painel de arquivos gerenciados e relatórios recebem hardening de feedback, concorrência e acessibilidade.

### Fixed

- Formatação do digest SHA-256 é adaptada à API do `sha2` 0.11 e recebe teste de regressão com valor conhecido.
- Exportação CSV passa a declarar explicitamente a permissão Tauri necessária para o diálogo nativo de salvamento.
- Erros internos de SQLite/SQLx deixam de atravessar a fronteira IPC como mensagens técnicas, preservando mensagens de validação úteis ao usuário.
- Falha de reconciliação da Agenda não pode mais deixar fato principal persistido parcialmente.
- Mudanças de caixa, lifecycle, transferências, arquivamento e reversões deixam de manter Agenda derivada em contexto obsoleto.
- Frontend não trata mais falha posterior de refresh como se a mutação já persistida tivesse falhado.
- Transferência externa de colônia criada ativa sem lifecycle anterior pode ser revertida quando o estado inicial `active` é historicamente derivável, sem fabricar lifecycle retroativo.
- Regras de duplicidade deixam de divergir entre CRUD e importação.
- Respostas assíncronas fora de ordem deixam de sobrescrever seleção atual ou encerrar loading pertencente a requisição mais nova.
- Arquivos gerenciados deixam de exibir sucesso enganoso quando somente a recarga posterior falha.

## [0.8.0] - 2026-08-30

### Added

- Fundação histórica para estados físicos de caixas, com transições `active`, `maintenance` e `retired`, consulta de histórico e proteção SQLite contra nova ocupação em caixa não ativa.
- Política temporal central para timestamps operacionais em horário local, normalizados para `YYYY-MM-DD HH:MM:SS` na fronteira Tauri.
- Validação histórica da disponibilidade da colônia para inspeções, alimentações e produção, permitindo lançamentos retroativos válidos anteriores a perda, inativação ou transferência externa.
- Teste explícito de upgrade a partir de um schema representativo da `v0.7.1`, preservando ocupações, eventos, fotos, documentos e relações ao aplicar a migration nova.
- Novo shell desktop enterprise com menu superior, barra contextual, sidebar agrupada e recolhível, workspace e status bar.
- Temas claro, escuro e seguir sistema baseados em tokens compartilhados, com preferência persistida localmente.
- Contexto visual persistente de meliponário ativo, incluindo visão consolidada e escopo operacional aplicado às telas que possuem contrato confiável.
- Componentes reutilizáveis para dialogs, confirmações, toolbars, ícones consistentes e fichas internas de registros.
- Ficha-resumo inicial de colônia como infraestrutura para áreas internas futuras.
- Migration `0014_audit_and_record_corrections.sql` com auditoria antes/depois, arquivamento administrativo, correção/anulação de fatos e suporte a reversões seguras sem apagar o histórico original.
- Políticas administrativas específicas para editar, arquivar, reativar ou excluir somente cadastros mestres nunca utilizados, além de correção/anulação para fatos operacionais.
- Migration `0015_operational_agenda.sql` com tarefas manuais e derivadas, prioridade, estados operacionais, linhagem de origem e histórico de reagendamento, cancelamento e conclusão.
- Agenda operacional com filtros por vencimento, tipo, prioridade, colônia e meliponário, criação manual, reagendamento, cancelamento, tarefa ignorada, duplicação e execução contextual.
- Execução transacional de tarefas de inspeção, alimentação e manutenção, registrando o fato real antes de concluir o compromisso correspondente.
- Reconciliação idempotente de tarefas derivadas de `next_inspection_at`, `next_feeding_at` e `next_maintenance_at`, incluindo recuperação de compromisso ausente sem duplicação.
- Centros operacionais dedicados de Colônia, Caixa e Meliponário, expondo Agenda, alertas e projeções contextuais sem criar nova fonte de verdade.
- Integração da Agenda ao shell/sidebar/router e atalhos de navegação entre Agenda, alertas, colônias e caixas.
- Testes frontend para rota da Agenda, contexto ativo, alertas acionáveis, conjunto de ações e consumo das fichas operacionais.
- Documentação dedicada da Agenda em `docs/AGENDA.md`.
- Central de Relatórios dedicada com visão operacional, produção, custos registrados, Agenda, histórico de colônia e consolidação por meliponário, calculados por serviços Rust tipados.
- Exportação CSV UTF-8 com separador `;`, ordem determinística, cabeçalhos humanos, escaping de conteúdo e proteção contra formula injection em campos textuais.
- Saída imprimível dos relatórios pela WebView e impressão do sistema, com CSS específico para papel e fundo claro mesmo quando a aplicação está em tema escuro.
- Documentação dedicada dos relatórios em `docs/REPORTS.md`, incluindo filtros, semântica de métricas, estado efetivo, CSV, impressão e limitações.
- Migration aditiva `0017_managed_attachments.sql` para anexos associados a meliponários, preservando metadata no SQLite e binários na área local gerenciada.
- Painel contextual de Arquivos no Record Center do Meliponário, com seleção por Dialog nativo, descrição, abertura, revelação e remoção confirmada.
- Diagnóstico de arquivos que cruza fotos e anexos registrados com o filesystem e informa assets ausentes ou arquivos sem referência, sem limpeza automática.
- Manifest v1 para backups completos, com formato, versão, schema e inventário de assets.
- Exportação JSON estrutural versionada com IDs, relações e metadata de fotos/anexos, declarando explicitamente que binários não estão incorporados.
- Estado da janela persistido pelo plugin oficial `tauri-plugin-window-state`.
- Thumbnails lazy para fotos de inspeção com limite de bytes para prévia e estados explícitos de arquivo ausente ou prévia indisponível.
- Documentação dedicada de arquivos gerenciados em `docs/FILES.md` e testes frontend dos fluxos de arquivos.
- Importação dedicada de listas de espécies em CSV, com seleção nativa, prévia antes da gravação, detecção de duplicidades e importação transacional sem alterar cadastros existentes nem assumir validação legal por estado.

### Changed

- `weak` e `recovering` passam a ser tratados como valores legados administrativamente ativos; condição de fraqueza operacional é derivada da última inspeção.
- Alertas usam a mesma referência temporal local e deixam de tratar `colonies.status = 'weak'` como fonte de verdade para fraqueza.
- Dashboard consolida `weak` e `recovering` legados na projeção administrativa `active`, mantendo força de manejo separada pela última inspeção.
- Timestamps de ocupação, ciclo de vida, inspeção, alimentação, produção, eventos, divisões, movimentações, manutenção, documentos e fotos são normalizados antes de chegar aos serviços existentes.
- A versão exibida no aplicativo deixa de ser hardcoded e passa a vir dos metadados reais do Tauri, com fallback seguro fora do runtime desktop.
- Dashboard passa a priorizar indicadores executivos, situação do plantel, ocupação, alertas, produção e movimentações em uma composição mais compacta.
- Meliponários, espécies, caixas, colônias, inspeções, alimentação, produção, histórico, divisões, movimentações, manutenção e ciclo de vida adotam toolbars, tabelas e dialogs no lugar de formulários permanentes nas telas principais.
- Fotos deixam de ocupar um conceito principal de navegação e permanecem acessíveis como contexto transitório dentro de Manutenção, sem perda de funcionalidade.
- A interface mantém abordagem desktop-first, mas passa a adaptar shell, sidebar, grids, toolbars, dialogs e tabelas sem depender de um piso estrutural de 900 px; `1024x768` é a faixa de primeira classe e `800x600` permanece operacionalmente suportado.
- Fatos anulados e operações revertidas deixam de participar das projeções operacionais atuais, mas permanecem visíveis em histórico e auditoria.
- Alertas de inspeção, alimentação e manutenção vencidas passam a usar tarefas pendentes da Agenda como fonte operacional, evitando um segundo vencimento derivado em paralelo.
- Alertas passam a transportar `task_id`, contexto de meliponário/caixa/colônia e `recommended_action`, permitindo navegação direta para Agenda ou manejo recomendado.
- O seletor de meliponário ativo passa a filtrar Agenda, alertas, Dashboard, colônias, caixas e fluxos de manejo, preservando catálogos globais apenas onde o domínio exige destinos externos ao contexto, como transferências.
- Dashboard passa a integrar resumo da Agenda e alertas acionáveis; quando há contexto ativo, indicadores sem contrato de escopo confiável não são misturados silenciosamente com a visão filtrada.
- Fichas de Colônia, Caixa e Meliponário passam a consumir projeções `record_center` do backend como hubs de leitura e navegação.
- A área `Dados` volta a ficar dedicada a backup, restauração e exportação estrutural, enquanto relatórios operacionais passam a possuir rota, menu e sidebar próprios.
- Relatórios operacionais aplicam estado efetivo no backend: fatos anulados ou revertidos não entram silenciosamente em totais válidos, e histórico completo/auditoria é um modo explícito.
- Fotos de inspeção deixam de exigir caminho digitado e passam a usar seleção nativa, contexto humano, abertura/revelação do arquivo e carregamento de prévia sob demanda.
- Backup completo passa a validar manifest, schema e inventário de mídia antes do staging; restauração aplica troca de banco/mídia com cópia de segurança e rollback local.
- JSON portátil passa a ter contrato estrutural explícito e não é apresentado como mecanismo de restauração completa.

### Fixed

- Nova ocupação é rejeitada explicitamente pelo backend quando a caixa de destino não está ativa.
- Próxima inspeção, alimentação e manutenção são rejeitadas quando anteriores ao fato que as originou após normalização temporal consistente.
- Confirmações críticas de ciclo de vida e remoção de fotos deixam de usar diálogos genéricos do navegador e passam a explicar a consequência da operação.
- Reconciliação da Agenda recupera tarefa derivada artificialmente ausente mantendo idempotência após execuções repetidas.
- Ordenação combinada dos alertas usa uma consulta externa após o `UNION ALL`, mantendo prioridade/data/chave compatíveis com SQLite.
- Reabertura de transporte temporário não pode criar dois transportes abertos para a mesma colônia, incluindo proteção contra bypass direto pelo SQLite.
- Registros de arquivos ausentes permanecem preservados e são sinalizados em vez de serem apagados silenciosamente.
- Falhas na gravação de metadata de anexo compensam a cópia física recém-criada, evitando arquivo gerenciado órfão no fluxo normal de importação.
- Dialogs preservam foco durante edição, menus de ações passam a flutuar sem deslocar tabelas e grupos de controles recebem espaçamento/wrapping consistente na camada visual compartilhada.
- Contraste dos temas claro/escuro, seleção de texto e composição responsiva recebem ajustes após testes manuais da release candidate.

## [0.7.1] - 2026-08-27

Correção de distribuição preparada após a primeira tentativa de empacotamento da tag `v0.7.0`.

### Fixed

- Declara explicitamente os ícones de bundle no `src-tauri/tauri.conf.json`, incluindo PNGs quadrados para Linux, `icon.ico` para Windows e `icon.icns` para compatibilidade de plataforma.
- Corrige a falha do AppImage que interrompia o bundler por não encontrar um ícone quadrado configurado.
- Corrige a falha do MSI/WiX que não encontrava um arquivo `.ico` configurado para o instalador Windows.

### Changed

- Sincroniza `package.json`, `src-tauri/Cargo.toml` e `src-tauri/tauri.conf.json` em `0.7.1`.
- Adiciona validação automática da configuração e existência dos ícones gerados antes do build desktop e dos bundles de distribuição.
- Mantém a tag `v0.7.0` imutável e utiliza um incremento `PATCH` em vez de reescrever a tentativa anterior.

## [0.7.0] - 2026-08-27

Primeira tag pública do projeto e primeira tentativa de distribuição. Esta versão consolida o desenvolvimento realizado antes da criação das primeiras tags públicas; os marcos `0.1` a `0.6` existiram como planejamento de evolução e não como releases publicadas.

O pipeline chegou a gerar o `.deb` no Linux e o instalador NSIS no Windows, mas a etapa completa de distribuição falhou antes da criação da GitHub Release: o AppImage exigia um ícone quadrado explicitamente configurado e o MSI/WiX exigia um `.ico` declarado no bundle. A tag foi preservada e a correção seguiu como `v0.7.1`.

### Added

- Fundação desktop com Rust, Tauri 2, React, TypeScript, Vite, SQLite e SQLx.
- Suporte a múltiplos meliponários, espécies, caixas físicas, colônias e histórico de ocupação de caixas.
- Inspeções com contexto histórico da caixa ocupada na data registrada.
- Eventos operacionais e biológicos e timeline unificada por colônia.
- Alimentação e suplementação com acompanhamento de próximo manejo.
- Produção de mel, pólen, própolis, cera, cerume e outros produtos.
- Divisões e multiplicações com criação de descendentes e consulta de genealogia.
- Movimentações internas, externas e transportes temporários preservando origem, destino e contexto histórico.
- Manutenção de caixas físicas sem confundir manutenção com troca de caixa.
- Alertas derivados de inspeções, alimentação e condição da colônia, sem estado paralelo persistido.
- Ciclo de vida explícito para perda, inativação e reativação de colônias.
- Documentos estruturados vinculados às movimentações, incluindo compatibilidade com o campo legado `document_reference`.
- Fotos vinculadas às inspeções com arquivos armazenados na área local de mídia e metadados mantidos no SQLite.
- Interface operacional para cadastros, inspeções, alimentação, produção, eventos, timeline, alertas, divisões, genealogia, movimentações, documentos, fotos, manutenção e ciclo de vida.
- Dashboard operacional derivado pelo backend com situação do plantel, força das últimas inspeções, distribuição por espécie, ocupação de caixas, alertas, produção e movimentações recentes.
- Backup do SQLite e da mídia, exportação portátil em JSON, relatório gerencial em Markdown e restauração preparada com validação de integridade e backup de segurança.
- Pipeline de bundles Linux (`deb` e AppImage) e Windows (NSIS e MSI).

### Changed

- CI ampliado para validar geração de ícones, build frontend, formatação Rust, `cargo check`, Clippy com warnings tratados como erro, testes e build Tauri sem bundle.
- Rust fixado em `1.94.1` para desenvolvimento e CI.
- Ícones desktop passam a ser gerados a partir de `assets/app-icon.svg`.
- Fluxo de distribuição padronizado em tags `v0.x.y`.
- Documentação reorganizada para refletir o estado real da aplicação e separar README, domínio, roadmap, gerenciamento de dados, distribuição e política de releases.

### Security

- Content Security Policy configurada para restringir a aplicação ao conteúdo local e aos protocolos necessários ao IPC e aos assets do Tauri.
- Cabeçalho `X-Content-Type-Options: nosniff` habilitado na configuração da aplicação.

[Unreleased]: https://github.com/marcelositr/MeliponarioManager/compare/v0.9.0...HEAD
[0.9.0]: https://github.com/marcelositr/MeliponarioManager/compare/v0.8.1...v0.9.0
[0.8.1]: https://github.com/marcelositr/MeliponarioManager/compare/v0.8.0...v0.8.1
[0.8.0]: https://github.com/marcelositr/MeliponarioManager/compare/v0.7.1...v0.8.0
[0.7.1]: https://github.com/marcelositr/MeliponarioManager/releases/tag/v0.7.1
[0.7.0]: https://github.com/marcelositr/MeliponarioManager/tree/v0.7.0
