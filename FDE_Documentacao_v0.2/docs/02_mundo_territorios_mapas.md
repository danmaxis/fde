# FDE-02 — Mundo e mapas do laboratório; extensão espacial opcional

> **Escopo principal:** mundo e mapas do **Simulation Lab**; ambiente é extensão opcional do FDE, não obrigação universal. Consulte o [mapa de fronteiras](11_fronteiras_fde_laboratorio_adaptadores.md).

> **FDE v0.1 · Especificação espacial**  
> Dependências: [visão](01_visao_principios_escopo.md), [economia](05_recursos_economia_logistica_influencia.md), [motor](07_motor_tempo_eventos_determinismo.md).

## 1. Duas escalas de visualização no laboratório

No **Simulation Lab**, a visualização expõe duas representações do **mesmo estado** (não são obrigatórias em qualquer mod):

- **Mapa mundial/macroscópico:** grid de territórios ou células, com topografia, biomas, infraestrutura, produção agregada, assentamentos, rotas, população, jurisdição e influência. Inspirado em mapas de estratégia, com resolução inicialmente sugerida de **24×24**.
- **Mapa de quadrante/local:** grid de detalhe de uma região selecionada, inicialmente **32×32** tiles, onde NPCs geométricos têm posições, deslocamentos e atividades observáveis em um estilo de leitura próximo a jogos táticos em tiles.

A relação mundo→quadrante deve ser explícita: cada `RegionId` aponta para zero ou uma malha local carregável. O quadrante é uma **visão e uma projeção de um conjunto de entidades**, não outro universo nem outro relógio. Mudar zoom, seleção ou aba não avança ticks nem cria entidades.

## 2. Modelo geográfico mínimo **do laboratório**

As estruturas abaixo são do `LabEnvironment`, não do `fde-core`. Jogos reais podem usar um grafo de locais sem mapa detalhado.


```text
World { id, width, height, regions, routes, calendar }
Region { id, cell, terrain, productivity, deposits, infrastructure,
         population, legal_jurisdictions, organizations_present,
         control_claims, local_map_ref? }
LocalMap { region_id, width, height, tiles, objects, anchors }
LocalTile { terrain, walkable, traversal_cost, occupancy, place_ref? }
Route { source, target, mode, distance, base_cost, capacity, status }
```

Identificadores estáveis e coordenadas inteiras. Use IDs separados de posições para permitir migração, comércio e mudanças no mapa. Uma pessoa possui `location` (região + coordenadas opcionais) e `travel_plan` (destino, progresso), nunca duas posições canônicas contraditórias.

## 3. Tipos de terreno e produção potencial

| Tipo | Potenciais | Modificadores ambientais | Risco de desenho |
|---|---|---|---|
| Planície | Agricultura, moradia, circulação | Deslocamento barato | Não gerar alimento sem trabalho/infraestrutura. |
| Floresta | Madeira, caça, coleta | Ocultação, movimento lento | Extração sujeita a regeneração. |
| Montanha | Pedra, minerais | Barreiras, defesa, transporte custoso | Reserva pode ser exaurível. |
| Rio | Água bruta potencial, pesca, transporte | Ponte/travessia, irrigação | **Não gera água potável automaticamente**; exige fonte e processo declarados. |
| Área rural | Alimentos, fibras | Fazendas, silos, estradas | Terra cultivável ≠ produção automática máxima. |
| Área urbana | Comércio, serviços, arrecadação | Consumo, emprego, infraestrutura | Serviços dependem de insumos e pessoal. |

A produção do tile é um **potencial**. Fórmula exploratória (não definitiva):

`produção = potencial × fator_infraestrutura × fator_mão_de_obra × fator_acesso × fator_sazonalidade`.

Um multiplicador pode ser 0. Para recursos finitos: `extração <= reserva`. Para renováveis: `reserva_seguinte = min(capacidade_ecológica, reserva + regeneração - extração)`. O MVP deve manter regras simples e verificáveis.

## 4. Espaço político não é um campo único

Um território contém relações independentes:

- `ownership`: propriedade de cada ativo (casa, fazenda, mina) e suas frações.
- `presence`: agentes, instalações e atividades presentes.
- `control`: capacidade de impor decisões ou impedir ações; pode ser contestada.
- `jurisdiction`: qual órgão tem competência legal para polícia, tributação, julgamento etc.
- `influence`: impacto econômico/social/cultural percebido, potencialmente multidimensional.

**Exemplo:** uma empresa possui o reservatório, a guarda controla a estrada, a prefeitura tem competência tributária e uma gangue extorque comerciantes. Não há necessidade de marcar toda a região como pertencente a um único grupo.

## 5. Rotas, conectividade e logística

No mundo, viagens ocorrem num **grafo de regiões**. Cada aresta tem capacidade, duração e custo calculados a partir do terreno e da infraestrutura. No quadrante, movimentos visíveis usam busca de caminhos como A* sobre tiles transitáveis. O custo global de uma viagem não depende de quantas vezes o jogador abre o mapa local.

Para MVP, adotar remessas como entidades discretas `Shipment { cargo, quantity, origin, destination, route, eta, status }`. Mercadoria só fica disponível no destino **após entrega**. Estoques em trânsito não podem ser consumidos simultaneamente na origem e no destino. Obstáculos e bloqueios afetam `eta`, capacidade da rota, risco e disponibilidade.

## 6. Onde ficam os NPCs quando não são observados?

A persistência não depende de renderização. Todos os NPCs nomeados têm posição lógica e atividade. Se estiverem no quadrante selecionado, mostram-se como figuras simples coloridas conforme afiliação; independentes usam cor neutra e contorno/ícone opcional. Cor por facção é um recurso de UI, **não** uma regra de lealdade/hostilidade.

Para NPCs distantes, usar uma agenda e progresso abstratos (trabalho/descanso/viagem). Para população de fundo, permitir representação agregada. A promoção de um agregado a NPC persistente é operação explícita, com seed/ID estável e sem criação duplicada.

## 7. Níveis de detalhe de simulação (LOD)

1. **LOD global:** produção, consumo, contratos, jurisdições e relações agregadas em todas as regiões.
2. **LOD persistente:** necessidades e decisões discretas de NPCs nomeados em qualquer região.
3. **LOD local visível:** trajetória interpolada, sprites geométricos, animações e seleção de objetos.

O LOD visual nunca pode alterar as decisões canônicas por estar renderizado. Eventos de interação física que existam apenas em jogos externos passam por um adaptador e são submetidos ao core como comandos observados. Para cumprir determinismo, distribuir RNG e resultados por identidade/evento ou definir ordenação estável de avaliação.

## 8. Elementos visuais e camadas

**Mapa do mundo:** cores/ícones do terreno; estradas e rios; assentamentos; filtros de recursos, produção, segurança, migração, legitimidade, controle e jurisdição; seleção de regiões; navegação para quadrante.

**Quadrante:** tiles, edifícios, pontos de recursos, NPCs com cabeça/corpo geométricos, indicadores de ação e necessidades, caminho/atividade atual, escala e velocidade de reprodução. Zoom/pan, hover e seleção não influenciam o domínio.

As propriedades Tiled podem alimentar os cenários como dados de importação. Manter **formato canônico próprio** no FDE para não atrelar regras ao esquema JSON do editor; importador Tiled trata layers e tags de terreno.

## 9. Exemplos de testes e invariantes

- `WorldCell(4,6)` referencia `RegionId(42)`; selecionar seu quadrante não produz novo tick.
- NPC muda de região durante viagem; nunca aparece simultaneamente em dois locais canônicos.
- Ponte bloqueada impede roteamento ou aciona rota alternativa com custo maior.
- Facção controla um distrito mas não possui todas as propriedades existentes nele.
- Produção rural cessa na ausência de mão de obra; potencial do solo permanece.
- Alternar LOD e câmera não modifica hash do estado da simulação após N ticks equivalentes.

## 10. Pendências e escolhas futuras

Biome/estação, agricultura detalhada, recursos minerais variados, clima, domínio marítimo, batalhas de mapa, construção procedural e geração de cidades estão **fora do MVP**. Definir escala física do tile e duração de viagens durante a implementação; antes disso, tratar distâncias como abstratas. Ver [FDE-09](09_dashboard_mapas_debug_web.md) para UI e [FDE-08](08_arquitetura_rust_api_dados.md) para estruturas de dados.


## 11. Limite arquitetural: espaço como capacidade, não pressuposto

**As seções 1–10 especificam prioritariamente o espaço do Simulation Lab, não do FDE Core.** Os mapas sintéticos 24×24/32×32 são propostas do laboratório. Outros cenários podem operar sobre um **grafo de lugares sem coordenadas** ou inteiramente sem mapa. A unidade regional espacial não é obrigatória para salários, reputação, cargos ou transações.

Na versão integrada a um jogo, o adaptador define o que sabe observar: assentamentos, bases e rotas; algumas células; ou geometria detalhada, quando realmente acessível. Desenhar um rio no laboratório não autoriza o Core a contabilizar água em mods. Rios e florestas são `Features`; água tratada e madeira são `Stocks` produzidos por `ExtractionSources` quando houver infraestrutura e permissões.

Veja as três alternativas operacionais em [FDE-11](11_fronteiras_fde_laboratorio_adaptadores.md), os contratos opcionais em [FDE-12](12_contratos_de_ambiente_e_recursos.md) e a decisão de integração cartográfica em [FDE-13](13_estrategias_de_integracao_cartografica.md).

### Teste de fronteira

Carregar duas facções e NPCs com cargos em lugares abstratos A/B sem grid; processar escassez de orçamento, prisão e sucessão. Toda regra que exigir tiles para executar esse teste está violando a separação Core/Lab.
