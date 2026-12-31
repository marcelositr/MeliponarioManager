# Gerenciamento e segurança dos dados

O MeliponarioManager é uma aplicação local-first. Os dados principais permanecem no computador do usuário, no diretório de dados da aplicação.

Este documento descreve backup, restauração e exportação estrutural. A arquitetura de fotos e anexos é detalhada em [FILES.md](FILES.md).

## Onde os dados vivem

A aplicação mantém:

- banco SQLite com os dados estruturados e metadados;
- arquivos gerenciados fora do banco, abaixo de `media/`;
- preferências de janela tratadas pelo desktop, independentes do domínio.

Os binários de fotos e anexos não são armazenados como BLOB no SQLite.

Estruturas atuais:

```text
media/inspections/<inspection-id>/
media/attachments/meliponaries/<meliponary-id>/
```

Os caminhos persistidos no banco são relativos ao diretório de dados.

## Backup completo

O backup completo é o mecanismo de recuperação integral da instalação.

Backups novos usam um diretório próprio:

```text
backup-<timestamp>-<id>/
├── meliponario.db
├── manifest.json
└── media/
```

O banco é criado por uma cópia consistente do SQLite. A árvore `media/` inclui fotos de inspeção e anexos gerenciados.

### Manifest v1

`manifest.json` identifica explicitamente o formato do backup e registra:

- `format`;
- `formatVersion`;
- data de criação;
- versão do aplicativo;
- versão do schema;
- nome do banco e seu hash SHA-256 (`databaseSha256`);
- raiz da mídia;
- inventário dos arquivos com caminho relativo, tamanho em bytes e hash SHA-256.

O manifest permite distinguir um backup completo atual de um diretório arbitrário ou de formatos legados e detectar alterações nos arquivos mesmo quando o tamanho continua igual.

## Validação da restauração

Nenhum material é promovido diretamente para o estado ativo.

Antes de preparar a restauração, a aplicação valida:

1. se o SQLite pode ser aberto;
2. `PRAGMA integrity_check`;
3. `PRAGMA foreign_key_check` sem violações;
4. conjunto completo de tabelas e colunas essenciais da versão declarada;
5. histórico de `_sqlx_migrations` contíguo, sem migration falha nem buraco;
6. faixa de schema reconhecida pela aplicação (banco mais novo que o aplicativo é recusado com mensagem própria);
7. quando existe manifest, formato e versão do manifest;
8. correspondência entre schema declarado e banco, incluindo o hash do banco;
9. caminhos relativos e confinados à pasta `media/`, e identificadores do banco seguros para virar componente de caminho;
10. presença, tamanho e SHA-256 de cada asset declarado;
11. equivalência entre o inventário declarado e a árvore física de mídia;
12. cruzamento banco×manifest: toda foto/anexo referenciado pelo banco precisa estar declarado, presente e íntegro.

Links simbólicos não são aceitos na árvore copiada para backup/restauração.

Backups sem manifest são tratados como legados/incompletos: a restauração só é preparada após confirmação explícita do usuário na tela, ciente de que sem hashes não há garantia de integridade. Mesmo no legado, as referências do banco precisam existir na árvore de mídia quando ela acompanha o backup. Restauração só de banco não mistura a mídia atual com o banco restaurado: a mídia anterior fica no backup de segurança/rollback e a área de arquivos começa vazia.

## Aplicação segura da restauração

A restauração não troca o banco enquanto a aplicação ainda está usando suas conexões.

Fluxo:

1. o conjunto é validado;
2. banco e mídia são copiados para um diretório temporário, sincronizados e publicados por rename em `restore.pending/`, com `restore.journal.json` gravado por último como marcador de conclusão e registro das fases da troca;
3. a aplicação informa que a restauração será aplicada na próxima abertura;
4. no startup, o conjunto staged é revalidado (hashes, schema e referências) antes de qualquer troca; se não conferir, ele é isolado em `restore.failed-<timestamp>/` e o estado atual é preservado;
5. o estado atual recebe uma cópia de segurança consistente em `backups/pre-restore-<timestamp>-<id>/` (banco via `VACUUM INTO`, capturando o WAL, mais a mídia);
6. banco atual e seus arquivos `-wal`/`-shm` são movidos juntos para a área de reversão — o WAL antigo nunca fica ao lado do banco restaurado — e o conjunto staged é promovido, fase a fase no journal;
7. queda de energia em qualquer ponto é retomada na abertura seguinte a partir do journal, sem descartar a reversão;
8. a área de reversão só é removida depois que o banco restaurado abre e migra com sucesso; se ele não abrir, o estado anterior é recuperado automaticamente.

O backup completo segue o mesmo desenho: monta em diretório temporário sob trava de mutação de mídia (importar/remover foto ou anexo espera), valida o resultado com as regras da restauração e só então renomeia para o destino, com o manifest gravado por último. Antes de aplicar migrations pendentes sobre um banco existente, a aplicação grava um snapshot `meliponario.pre-migration-v<versão>-<timestamp>.db` ao lado do banco. Uma segunda abertura do aplicativo apenas foca a janela existente (single-instance), nunca disputa o mesmo diretório de dados.

Artefatos internos têm retenção automática: os 5 backups completos mais recentes, os 3 backups de segurança pré-restauração mais recentes e os 10 exports (JSON/relatório) mais recentes são mantidos; os demais são removidos após cada nova geração. Cópia, hash e validação pesados rodam fora das threads async do runtime, sem travar a interface.

## Exportação portátil em JSON

A exportação JSON é **estrutural, versionada e abrangente**.

O JSON inclui:

- identificação de formato e versão;
- versão do aplicativo e schema;
- IDs e relações persistidos;
- tabelas de domínio e auditoria;
- metadados de `inspection_photos`;
- metadados de `managed_attachments`.

Os bytes de fotos e anexos **não são incorporados**. O documento declara `assetsEmbedded: false`.

Não existe importador JSON destrutivo. A recuperação integral permanece responsabilidade do backup completo. Essa separação evita prometer uma restauração completa quando os binários não estão presentes.

## Relatórios e CSV

A Central de Relatórios é uma ferramenta de consulta operacional e gerencial separada da área **Dados**.

As finalidades são diferentes:

- **Backup completo**: recuperação do estado da instalação;
- **JSON portátil**: interoperabilidade e inspeção estrutural;
- **CSV de relatório**: análise humana e planilhas;
- **Relatório imprimível**: leitura, impressão ou PDF produzido pelo sistema operacional.

CSV e impressão não são mecanismos de backup nem novas fontes de verdade. Eles são derivados somente dos registros persistidos.

Os CSVs usam a caixa de diálogo nativa para salvar e ficam no destino escolhido pelo usuário. Eles não passam automaticamente a integrar o armazenamento gerenciado.

Consulte [REPORTS.md](REPORTS.md).

## Diagnóstico de arquivos

A área **Dados** possui uma verificação explícita de consistência entre SQLite e sistema de arquivos.

Ela examina fotos e anexos e informa:

- quantidade registrada;
- quantidade fisicamente encontrada;
- registros cujo arquivo está ausente;
- arquivos físicos sob as áreas gerenciadas que não possuem referência no banco.

O diagnóstico é somente leitura. Nenhum registro ou arquivo órfão é apagado automaticamente. Condições de permissão, destino não gravável, banco inválido e incompatibilidade de schema são tratadas pelos fluxos de sistema de arquivos, backup e restauração com mensagens públicas e sem promover estado inválido.

## Arquivo ausente

Quando um asset registrado não é encontrado no disco:

- os metadados permanecem no SQLite;
- a UI informa **Arquivo não encontrado**;
- ações que dependem do binário são desabilitadas;
- o usuário pode usar diagnóstico ou backup para investigar/recuperar o estado.

A ausência física não é tratada como autorização implícita para apagar histórico.

## Relatório gerencial legado em Markdown

O backend ainda contém a saída textual gerencial criada na série anterior para compatibilidade. A interface principal direciona consultas operacionais para a Central de Relatórios dedicada.

Essa saída é derivada e não constitui fonte de verdade.

## O que não acontece

- o MeliponarioManager não envia automaticamente o banco ou arquivos para nuvem;
- arquivos de mídia não viram BLOB no SQLite;
- JSON, CSV e impressão não alteram o estado do domínio;
- JSON não é apresentado como backup completo;
- não existe importação JSON destrutiva;
- restauração não troca silenciosamente o estado ativo sem validação e cópia de segurança;
- diagnóstico não apaga automaticamente arquivos ou registros;
- CSV exportado não é tratado como anexo gerenciado.

## Validação de campo

As verificações automatizadas validam build, lint, testes e contratos de código. A validação real do desktop exige ambiente gráfico e interação com o sistema operacional. Testes manuais devem cobrir tamanhos de janela, temas, teclado, seletores nativos, prévias, abertura/revelação, arquivos ausentes, backup e restauração após reinício e persistência de `window-state`.

## Recomendações durante a fase experimental

- mantenha também backups externos do diretório de dados;
- valide restauração com dados de teste antes de depender de uma única cópia;
- preserve backups importantes em mídia diferente do disco principal;
- execute periodicamente o diagnóstico de arquivos;
- ao reportar falhas, registre versão do aplicativo, sistema operacional e sequência de passos sem expor dados pessoais desnecessários.

## Compatibilidade

O formato de backup e o formato JSON possuem versionamento próprio. Mudanças futuras que alterem seus contratos devem elevar a respectiva versão de formato e manter validação explícita de compatibilidade.

A versão do produto permanece independente desses números de formato.
