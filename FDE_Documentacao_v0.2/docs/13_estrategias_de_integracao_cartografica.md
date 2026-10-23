# FDE-13 — Estratégias de mapa para mods: opções, custos e recomendação

> **Classificação:** estudo de viabilidade e decisão arquitetural. **Recomendação:** integração inicialmente **sem exportação obrigatória de mapa**, com locais e conexões semânticas; enriquecimento seletivo quando comprovado. **Relacionados:** [FDE-02](02_mundo_territorios_mapas.md), [FDE-11](11_fronteiras_fde_laboratorio_adaptadores.md), [FDE-12](12_contratos_de_ambiente_e_recursos.md) e [FDE-14](14_protocolo_adapter_sincronizacao.md).

## 1. Pergunta de pesquisa

Uma simulação de facções precisa conhecer o mapa completo do jogo para funcionar? **Não.** Precisa conhecer localizações e ligações apenas para regras que dependam de deslocamento, jurisdição, produção espacial ou controle de território. A maior parte das regras de governança, abastecimento abstrato, reputação, emprego, sucessão e contratos funciona com entidades e relacionamentos sem coordenadas.

O desafio maior não é desenhar o mapa no dashboard: é descobrir **o que o jogo expõe, quando expõe, se os dados são atualizados e quais consequências o mod consegue aplicar sem quebrar seu mundo**.

## 2. Opções avaliadas

### A — Sem mapa no FDE: facções e relações apenas

**Entrada:** IDs nativos, líderes, membros, estoques ou indicadores, relações entre instituições. **Vantagens:** esforço mínimo, nenhuma exportação de terreno, robustez contra carregamento por células, aplicável a qualquer mod com eventos básicos. **Limitação:** nada de custos de viagem, rotas e controle local automático. **Uso recomendado:** modo mínimo e fallback obrigatório.

### B — Grafo semântico de lugares, rotas e instalações (recomendado)

**Entrada:** assentamentos, mercados, bases, distritos e conexões identificadas. A geografia pode vir de leitura seletiva da API do jogo **ou de um manifesto estático feito pelo modder**. **Vantagens:** logística, influência regional, migração e jurisdição viáveis; dados relativamente pequenos; não exige parsear geometria proprietária. **Riscos:** distâncias abstratas e cobertura incompleta. **Mitigação:** rótulo `mode=semantic_graph`, pesos calibráveis e proveniência por aresta.

### C — Exportação parcial sob demanda

**Entrada:** informações limitadas à região corrente: NPCs, postos, estabelecimentos, obstáculos ou tiles selecionados. **Vantagens:** permite inspecionar regiões e acompanhar impactos locais sem exportar o mundo inteiro. **Riscos:** APIs que veem só células carregadas, custos de polling, expiração de dados. **Uso:** segundo estágio opcional.

### D — Importação offline de dados e mapas existentes

**Entrada:** dados estáticos, arquivos autorizados de modding, XMLs de assentamentos ou cenas que possuam documentação. **Vantagens:** mapa inicial mais fiel, poucas consultas em tempo real. **Riscos:** formatos de versões, trabalho manual, licenças e incompatibilidade com mudanças do save. **Uso:** enriquecimento de adaptadores específicos, nunca pré-requisito universal.

### E — Extração completa de mapa, navmesh ou worldspace

**Entrada:** grandes estruturas de geometria, terrenos e conectividade. **Vantagens:** possível fidelidade espacial alta. **Riscos:** APIs heterogêneas, custo de engenharia, limitações de acesso, incompatibilidade legal/técnica, memória, alterações de versão e imprecisão em interiores. **Uso:** evitar como caminho inicial.

### F — Proxy procedural gerado pelo FDE

**Entrada:** posições e conexões mínimas; o laboratório fabrica quadrantes para **visualização ilustrativa**. **Vantagens:** ótimo para demonstrar dinâmica em web. **Risco:** representar topografia não verdadeira como se fosse a do jogo. **Uso:** permitido no laboratório; em mod, apenas representação claramente abstrata, nunca fonte de verdade sobre terreno real.

## 3. Matriz comparativa

Notas relativas propostas de 1 (desfavorável) a 5 (favorável), **avaliação de design, não benchmark medido**.

| Opção | Baixo custo de implementação | Portabilidade | Geografia fiel | Suporta logística | Robustez de atualização |
|---|---:|---:|---:|---:|---:|
| A — Sem mapa | 5 | 5 | 1 | 1 | 5 |
| **B — Grafo semântico** | **4** | **5** | **3** | **4** | **4** |
| C — Consulta local | 3 | 3 | 4 | 3 | 2 |
| D — Importação offline | 2 | 2 | 4 | 4 | 2 |
| E — Extração integral | 1 | 1 | 5 | 5 | 1 |
| F — Proxy procedural | 4 | 5 | 1 (real) | 2 | 4 |

**Decisão: adotar B e obrigatoriamente suportar A.** Adicionar C e D como provedores opcionais. E não é pré-requisito; F fica restrito ao laboratório/projeção esquemática.

## 4. O grafo mínimo

```json
{
  "schema_version": 1,
  "source": "adapter:manual_manifest",
  "map_mode": "semantic_graph",
  "locations": [
    {"id":"loc:market","kind":"market","name":"Mercado","position":null},
    {"id":"loc:fort","kind":"security_base","name":"Posto da Guarda","position":null},
    {"id":"loc:village","kind":"settlement","name":"Vila","position":null}
  ],
  "edges": [
    {"id":"e1","from":"loc:market","to":"loc:fort","cost":2,"mode":"road","bidirectional":true},
    {"id":"e2","from":"loc:market","to":"loc:village","cost":5,"mode":"route","bidirectional":true}
  ]
}
```

`cost` são **unidades abstratas versionadas e documentadas**, não minutos reais sem fonte. `position: null` é legítimo. O mapa web pode aplicar layout de grafo automático e exibir essas localidades sem fingir um mapa topográfico fiel. Cada nó pode ter facções presentes, controle, proprietários e jurisdição como relações separadas.

## 5. Experimentos por jogo

### Fallout 4

Primeiro alvo: assentamentos selecionados, indicadores de workshop, vínculos de comércio/rotas **somente se o adaptador conseguir observá-los ou receber um manifesto**, NPCs/organizações suportados e eventos de alteração. A existência de sistema nativo de água e alimento em assentamentos não torna rios genéricos recursos naturais FDE. Um rio pode ser um requisito de colocação de purificador sem nunca precisar virar um nó ou tile exportado. Fontes: documentação comunitária de `WorkshopScript` e itens de assentamento em [FDE-16](16_fontes_riscos_licenciamento.md).

**PoC:** dois assentamentos, um fornecedor, uma guarda; importar capacidade de água e reduzir patrulhas após escassez de recursos declarados. Nada de leitura completa de worldspace.

### Red Dead Redemption 2

Primeiro alvo: cidades, acampamentos, estradas conceituais e gangues. Em vez de capturar o terreno, manter um manifesto de locais conhecidos e amarrar NPCs nativos à localização observada quando disponível. A disponibilidade de APIs para grupos de relacionamento não equivale a uma API de economia territorial completa. **PoC:** gangue perde suprimentos, patrulhas reduzem e jornal/debug registra mudanças; confirmar em jogo cada efeito físico.

### RimWorld

Tem malhas de células, mapas locais e dados de mundo; conforme API de mod e versão, o adaptador pode fornecer localização de assentamentos, estoques e características regionais. **PoC:** importar um assentamento e capacidade logística; exportação detalhada de terreno é opcional para inspeção local. Um rio no tile do jogo não implica, sozinho, produção de água potável.

### Bannerlord

Campanha oferece reinos, clãs, assentamentos e grupos móveis. Preferir localidades e conectividade/custos derivados de APIs ou dados declarados. **PoC:** cadeias de abastecimento entre cidade e vila, perda de líderes e efeito em recrutamento. As cenas táticas locais não precisam ser exportadas ao FDE.

### Kingdom Come: Deliverance

As ferramentas oficiais baseadas em CRYENGINE permitem examinar dados e cenas, mas isso **não é prova de que exista uma API runtime para enumerar mundo inteiro ou controlar todos NPCs**. Começar com cidades/aldeias e mercados em manifesto curado. Provar depois, com spike específico, quais eventos e entidades podem ser observados e modificados. Não adotar 'rio gera água' por associação temática.

### OpenMW / Morrowind

A API Lua distingue scripts globais de locais e células ativas de inativas. Esse modelo ilustra precisamente por que o FDE deve aceitar observações parciais com validade temporal. Pode-se mapear assentamentos e células relevantes sem exigir leitura indiscriminada de todos os objetos.

## 6. Importação e sincronização progressivas

```text
Manifesto estático / Observações autorizadas
               |
          Validação de IDs
               |
     Grafo semântico versionado
               |
      Enriquecimento seletivo
               |
    Ambiente consultável pelo FDE
               |
     Decisões / pedidos de efeito
               |
      Adapter valida e confirma
```

**Bootstrap:** construir nós estáveis uma vez (IDs persistentes). **Atualização:** aplicar alterações incrementais como `route_blocked`, `location_control_changed`, `facility_disabled`. **Reconciliação:** comparar snapshots nas ocasiões apropriadas. **Remoção:** nunca deletar nó ainda referenciado por entidade sem plano de migração.

## 7. Casos difíceis e tratamento

- **Interiores/instâncias:** usar `LocationId` distinto e ligação `inside_of`; não deduzir coordenadas globais.
- **Local não carregado:** última observação fica marcada como antiga, não como posição atual.
- **NPC se teletransporta por script:** fato de jogo atualiza localização lógica; não simular caminhada inexistente.
- **Fast travel:** deslocamento físico nativo prevalece; FDE registra acontecimento, não inventa trajeto retroativo.
- **Ponte destruída:** evento altera aresta; não recalcular um navmesh global no Core.
- **Rotas dinâmicas desconhecidas:** `Unknown` exige fallback configurado, não travessia automática.
- **Mudança de mapa/versão:** fingerprints de nós, IDs estáveis e relatório de itens não resolvidos.

## 8. Plano de prova de viabilidade (spikes)

1. **Sem jogo:** construir 3 nós e 2 arestas, simular 1.000 ticks, provar logística e inexistência de dependência de mapa.
2. **Manifesto estático:** adicionar 12 locais curados manualmente; inspecionar integração HTTP e dashboard.
3. **Jogo candidato:** observar 1 local e 1 indicador em runtime, sem alteração de save.
4. **Fato → Core:** importar um evento real de NPC/produção para a simulação.
5. **Core → jogo:** produzir um único efeito reversível e confirmado.
6. **Após sucesso:** verificar se terreno detalhado acrescenta algo ao gameplay que justifique custo.

### Critério de escolha final

A alternativa B será rejeitada apenas se **uma mecânica prioritária for comprovadamente impossível** sem geometria detalhada. Nesse caso, ampliar somente o adaptador afetado. A prioridade é preservar modabilidade e confiança no estado, não maximizar fidelidade cartográfica da interface web.
