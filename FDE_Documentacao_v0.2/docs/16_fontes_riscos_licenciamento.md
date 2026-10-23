# FDE-16 — Fontes técnicas, riscos de integração, patentes e publicação

> **Classificação:** pesquisa contextual e gestão de riscos; não há parecer jurídico. **Data-base:** outubro de 2026. **Relacionados:** [FDE-10](10_roadmap_testes_modding_licencas.md), [FDE-12](12_contratos_de_ambiente_e_recursos.md), [FDE-13](13_estrategias_de_integracao_cartografica.md), [FDE-14](14_protocolo_adapter_sincronizacao.md).

## 1. Critérios para avaliar modding

Diferenciar sempre quatro dimensões:

1. **Ler:** o jogo ou mod fornece localização, inventário, estado de NPC, facção, serviços e mapa?
2. **Escrever:** é possível aplicar consequência no mundo sem violar invariantes do jogo, quests e saves?
3. **Persistir:** a alteração sobrevive a reload/fast travel e pode ser reconciliada?
4. **Distribuir:** o projeto pode ser instalado legalmente e sem extrair/republicar assets proprietários?

Uma engine ter editor de mapas não prova que um mod runtime consegue exportar mapa completo. Uma API de eventos de NPCs não prova manipulação segura de facções.

## 2. Casos: água de rio como recurso

### Fallout 4

O jogo dispõe de métricas de água nos assentamentos e objetos de produção, inclusive purificadores associados a água e bombas em solo. Isso permite mapear **capacidade de abastecimento de assentamento** como um serviço FDE. Não é necessário exportar rios, e não seria correto supor que todo rio tem quantidade, qualidade e estoque modelados para NPCs. Fonte comunitária: [Fallout 4 settlement water](https://fallout-archive.fandom.com/wiki/Water_%28Fallout_4%29), [Settlement items](https://fallout-archive.fandom.com/wiki/Fallout_4_settlement_items), [WorkshopScript](https://fallout.fandom.com/wiki/WorkshopScript.psc).

### RimWorld

O jogo trabalha com necessidades explicitamente modeladas, como alimentação e descanso. Uma célula de rio pode ter atributos de terreno e passagem, mas não se deve supor que 'água do rio' esteja representada como estoque econômico automaticamente potável/consumível na instalação básica. Fontes: [Needs](https://rimworldwiki.com/wiki/Needs), [TerrainDefs](https://github.com/RimWorldMod/RimworldModdingFiles/blob/master/Defs/TerrainDefs/Terrain.xml), [Modding Tutorials](https://rimworldwiki.com/wiki/Modding_Tutorials). Mods podem ampliar necessidades e tratamento de água; cada pacote exige um perfil separado.

### Kingdom Come: Deliverance

Há água potável representada como item/bebida e contexto de poços na ambientação, mas **isso não demonstra que rios são depósitos programáveis acessíveis por mod runtime**. As ferramentas oficiais de modding permitem inspecionar dados e cenas, não garantem APIs completas para economia emergente. Fontes: [Drinking water](https://kingdomcomedeliverance.wiki.gg/wiki/Drinking_water), [ferramentas oficiais anunciadas pela CRYENGINE](https://www.cryengine.com/news/view/official-modding-tools-released-for-kingdom-come-deliverance).

**Conclusão técnica:** o Core pergunta por `supply_treated_water` ou `can_extract_water`, e não exige `RiverTile`. O mapeamento é contextual, documentado e testável.

## 3. Pesquisas e fontes para mapas/adaptadores

| Jogo/ferramenta | Referência verificável | O que ela suporta como premissa de planejamento | O que **não** prova |
|---|---|---|---|
| Bannerlord | [Moddocs oficiais](https://moddocs.bannerlord.com/); [Settlement/Modding comunitário](https://docs.bannerlordmodding.com/_tutorials/new_settlements) | Mods C#, dados de assentamentos, estruturas de campanha | Exportação padronizada completa de terreno e relações para FDE |
| RimWorld | [Wiki de modding](https://rimworldwiki.com/wiki/Modding_Tutorials) | Amplo ecossistema de dados e código de mods | Um protocolo FDE pronto ou estabilidade entre versões |
| OpenMW | [Visão geral Lua](https://github.com/OpenMW/openmw/blob/master/docs/source/reference/lua-scripting/overview.rst) | Diferenças entre scripts globais, locais e células ativas | Acesso local irrestrito a qualquer célula descarregada |
| Kingdom Come | [CRYENGINE modding tools](https://www.cryengine.com/news/view/official-modding-tools-released-for-kingdom-come-deliverance) | Ferramentas para dados e cenas | API runtime de leitura integral de mundo |
| Phaser | [Tilemaps](https://docs.phaser.io/api-documentation/function/tilemaps) | Importação de arrays/Tiled JSON no laboratório | Dependência necessária ao Core |
| Tiled | [JSON](https://doc.mapeditor.org/en/latest/reference/json-map-format/), [custom properties](https://doc.mapeditor.org/en/stable/manual/custom-properties/) | Autoria e exportação de cenário sintético | Formato cartográfico universal de mods |

**Nenhum desses links substitui um spike no jogo instalado**: versões, mod loaders e APIs mudam. Para RDR2, suporte de mods nativos/.NET requer verificação por build específica; não assumir poderes de manipulação de worldspace por analogia com mods de gameplay publicados.

## 4. Classificação de compatibilidade a ser preenchida por testes

| Integração | Sem mapa | Grafo semântico | Exportação local | Efeito nativo confiável |
|---|---|---|---|---|
| Fallout 4 | Projeto viável | Manifesto + indicadores | A verificar | A provar por operação |
| RDR2 | Projeto viável | Manifesto curado | A verificar | A provar por operação |
| RimWorld | Projeto viável | Dados de assentamentos/caravanas | Promissor; medir | A provar por operação |
| Bannerlord | Projeto viável | Campanha/assentamentos | Só se útil | A provar por operação |
| Kingdom Come | Projeto viável apenas se houver ponto de integração | Manifesto curado | Incerto | Incerto |
| OpenMW | Projeto viável | Células/locais | Potencial limitado por visibilidade | A provar |

'Viável' na primeira coluna indica que o **Core aceita esse modo**, não que foi demonstrado um adaptador que intercepte eventos daquele jogo.

## 5. Propriedade intelectual e patentes

As patentes Warner relacionadas ao chamado Sistema Nêmesis merecem análise cuidadosa: [US10926179B2](https://patents.google.com/patent/US10926179B2/en), [US11660540B2](https://patents.google.com/patent/US11660540B2/en), [US12201908B2](https://patents.google.com/patent/US12201908B2/en) e o pedido publicado [US20250108303A1](https://patents.google.com/patent/US20250108303A1/en). Seus textos e status devem ser reexaminados no momento de lançamento.

**Nenhuma arquitetura proposta assegura ausência de infração.** A ideia de instituições e recursos é conceitualmente distinta de mecanismos centrados em hierarquia de NPCs, mas sequências envolvendo jogador → NPC → status hierárquico → comportamento de outro NPC podem merecer avaliação específica. A análise de liberdade de operação (*Freedom to Operate*) deve considerar o produto implementado, reivindicações aplicáveis, jurisdições, equivalentes e histórico legal, com profissional habilitado.

O projeto não deve copiar código, assets, nomes, personagens, interfaces nem dados extraídos de jogos ou mods de terceiros. O uso de um mod conhecido como inspiração não concede licença para reutilizar sua implementação. Distribuir documentação aberta ou código de fonte aberta não concede direitos sobre patentes de terceiros.

## 6. Licenciamento proposto

| Artefato | Licença em avaliação | Observação |
|---|---|---|
| Núcleo Rust | Apache-2.0 | Permissiva, contempla concessão limitada de patentes dos contribuidores conforme termos |
| Servidor, CLI, UI e adaptadores próprios | Apache-2.0, sujeito a dependências | Revisar regras de cada jogo |
| Textos originais de especificação | CC BY-SA 4.0 | Crédito e compartilhamento na mesma licença/compatível |
| Cenários de teste e dados originais | CC0 ou CC BY 4.0 | Definir conforme objetivo e autoria |
| Assets de jogos comerciais | **Não redistribuir** | Dependem da licença do titular |

A decisão de licenciar deverá vir acompanhada de `LICENSE`, `LICENSES` e política clara de contribuições. Creative Commons em geral não é a escolha recomendada para código fonte; ver [FAQ da CC](https://creativecommons.org/faq/#can-i-apply-a-creative-commons-license-to-software).

## 7. Principais riscos e critérios de encerramento

| Risco | Consequência | Mitigação / teste |
|---|---|---|
| Presumir mapa completo disponível | Mod inviável em jogo inicial | Grafo semântico e ambiente opcional |
| Presumir rio = água utilizável | Economia fictícia e números duplicados | `Feature` diferente de `Stock` e `Service` |
| Dupla simulação de produção | Recursos aparecem em duplicidade | Ownership por fluxo e reconciliação |
| NPC morto em jogo, vivo no Core | Decisões incoerentes | Eventos nativos com autoridade e revalidação |
| NPC virtual aparenta ser aliado sem ser | Combate/quest inconsistente | Projection valida hostilidade nativa |
| Mudança do save | IDs e observações inválidos | `save_epoch` + snapshot associado |
| UI determina regra | Abuso de renderização e inconsistência | FDE Core headless como única fonte |
| Dependência de engine de mod não permitida | Bloqueio de distribuição | Verificar política de modding e distribuição |
| Implicações de patentes | Risco de lançamento | FTO antes da distribuição |

## 8. Regras para afirmações no projeto

Usar os rótulos **verificado por fonte**, **verificado em spike**, **hipótese**, **planejado**, **desconhecido**. Um artigo ou documentação de jogo que demonstra um tipo de entidade não prova capacidade completa de leitura/escrita por mod. Métricas do laboratório são sintéticas; não apresentá-las como comportamento nativo dos jogos. Alterações das versões das APIs precisam reabrir avaliações anteriores.
