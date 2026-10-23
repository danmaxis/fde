# FDE-11 — Fronteiras: motor, ambiente, laboratório e adaptadores

> **Classificação:** arquitetura transversal / decisão fundadora. **Estado:** proposta recomendada para v0.2. Leia antes de implementar qualquer módulo. **Relacionados:** [FDE-01](01_visao_principios_escopo.md), [FDE-07](07_motor_tempo_eventos_determinismo.md), [FDE-08](08_arquitetura_rust_api_dados.md), [FDE-12](12_contratos_de_ambiente_e_recursos.md) e [FDE-13](13_estrategias_de_integracao_cartografica.md).

## 1. Decisão principal

**O FDE não é um jogo, uma engine gráfica nem um gerador obrigatório de terreno.** É um sistema de dinâmica socioinstitucional e econômica, alimentado por fatos, capacidades e relações observáveis, capaz de funcionar com ou sem coordenadas espaciais. O simulador demonstrativo é **um produto consumidor do FDE**, não a especificação universal do motor.

Essa distinção resolve um problema real de portabilidade: um rio tem aparência e propriedades diferentes em Fallout 4, RimWorld, Kingdom Come: Deliverance ou num mundo procedural feito para o laboratório. Não faz sentido introduzir `RiverTile` como uma dependência do comportamento institucional de um policial, de um comerciante ou de uma facção.

## 2. Quatro responsabilidades separadas

| Camada | Responsabilidade | Não deve conter |
|---|---|---|
| **FDE Core (obrigatório)** | Pessoas, organizações, cargos, necessidades declaradas, recursos econômicos, contratos, decisão, reputação, eventos e causalidade | Tiles, renderização, eventos de clique, asset de jogo, definição universal de rio |
| **FDE Environment (opcional)** | Serviços de localização, acessibilidade, fontes de recursos e risco ambiental, quando oferecidos | Regras de NPC específicas de Fallout/RimWorld, gráficos |
| **Game Adapter (por jogo)** | Traduz observações do jogo em fatos canônicos e decisões FDE em alterações compatíveis | Nova lógica política paralela, mapa inventado como se fosse verdadeiro |
| **Simulation Lab / MVP** | Ambiente sintético, mundo 24×24, quadrante 32×32, personagens geométricos, UI web, instrumentos e controles | Requisitos impostos a todos os adaptadores |

Um componente adicional, **Projection/Sync**, acompanha o runtime e trata confirmação de alterações, idempotência, limites, reconciliação e diferenças entre estados. Não possui uma segunda simulação social.

### Diagrama de dependências

```mermaid
flowchart TB
  LAB[Laboratório web + Phaser + mundo sintético] --> HOST[Runtime / Scheduler]
  MOD[Adaptador do jogo] --> BRIDGE[Bridge / Projection / Sync]
  BRIDGE --> HOST
  HOST --> CORE[FDE Core: pessoas, facções, recursos, decisões]
  HOST --> ENV[Environment API opcional]
  LAB -. oferece .-> ENV
  MOD -. oferece ou não .-> ENV
  CORE -. consulta capacidades, sem dependência concreta .-> ENV
```

O diagrama representa **dependências de interfaces**, não obriga o uso de um processo separado. O laboratório hospeda um provedor concreto de ambiente; um adaptador real pode fornecer somente dados semânticos.

## 3. O que é uma afirmação do núcleo?

O Core pode afirmar que `npc_17` pertence à Guarda, que possui um cargo de comandante, que `faction_2` tem uma dívida vencida e que a execução de uma patrulha requer determinada capacidade operacional. Essas informações são definidas no domínio do FDE, com proveniência.

Ele **não pode inferir**, sem observação ou contrato, que existe um rio acessível perto da Guarda, que a água é potável, que um quadrante é atravessável ou que o jogo permite prender determinado NPC. Mesmo um dado fornecido pelo adaptador carrega validade espacial, temporal e semântica.

## 4. Núcleo sem mapa: exemplo completo

Uma simulação válida pode conter apenas:

```yaml
scenario_id: trade_and_law_v1
clock: {tick_unit: hour}
organizations: [city_guard, merchants_guild, smugglers]
people: [guard_captain, independent_trader, trader_leader]
locations:
  - {id: market, type: district}
  - {id: barracks, type: facility}
connections:
  - {from: market, to: barracks, travel_cost: 2}
resources:
  - {owner: city_guard, kind: credits, amount: 200}
contracts:
  - {provider: merchants_guild, customer: city_guard, service: provisions, units_per_day: 10}
features:
  geography: abstract_graph
  source_extraction: false
  institutional_succession: true
```

Não há grid, floresta, geometria nem água natural. Mesmo assim, podem ocorrer atraso salarial, prisão, falência, influência comercial e deserção. `provisions` é um bem ou serviço econômico acordado, não uma declaração de que o jogo possui terreno agrícola.

## 5. Núcleo com ambiente fornecido

Um laboratório pode adicionar `terrain=farm`, `production_potential=food`, `road_capacity`, coordenadas e personagens desenhados. O Core **continua recebendo oportunidades de produção e custos**, não imagens, tiles nem rios como objetos obrigatórios. O adaptador oferece uma projeção de ambiente adequada ao cenário e pode ser desativado sem recompilar as regras institucionais.

## 6. Matriz de propriedade e verdade

| Informação | Autoridade usual no laboratório | Autoridade usual em mod | Política |
|---|---|---|---|
| Vida e morte de NPC nativo | FDE | Jogo | No mod, fato observado pelo jogo prevalece |
| Inventário de item nativo | FDE | Jogo | Preferir leitura e reconciliação, não descontar duas vezes |
| Saldo de conta abstrata FDE | FDE | FDE | Aplicar com log e contrato de conversão |
| Localização física e colisão | Provedor sintético | Jogo | Core não move entidades nativas sem confirmação |
| Filiação institucional FDE | FDE | FDE, restrita pelo adaptador | Pode diferir de faction ID nativo, deve ser sinalizada |
| Afiliação/hostilidade nativa | Laboratório | Jogo | Nunca afirmar projeção até obter confirmação |
| Evento causal e decisão política | FDE | FDE | Derivado de fatos e políticas conhecidas |
| Cor, animação, câmera, zoom | Web | Jogo | Apenas apresentação |

A propriedade pode variar por entidade e operação: uma facção original do jogo e uma organização puramente virtual podem ter políticas de autoridade diferentes.

## 7. Recursos, capacidades e ações: fronteira semântica

O motor usa **tipos de recursos nomeados pelo cenário** e *serviços/capacidades*, como `supply_drinking_water`, `can_patrol`, `transport_capacity`. Não exige que exista no jogo um item inventariável chamado `water`. A função de adaptação pode associar `supply_drinking_water` à produção de um purificador em Fallout 4, à rede de fornecedores de uma vila medieval, ou a uma estação de tratamento no cenário sintético.

**Não converter automaticamente atributos visuais em estoques.** `terrain=river` não implica `water += X` por tick. Uma fonte precisa de regras de extração, acessibilidade, tecnologia, mão de obra e capacidade, se o cenário solicitar essa conversão.

## 8. As três formas de operação

1. **Headless institucional:** nenhum `EnvironmentProvider`; dados e relações declarados; adequado para testes, benchmarks e jogos com pouca API espacial.
2. **Híbrido semântico:** adaptador publica locais, rotas, serviços e produção agregada; opção recomendada para o primeiro mod.
3. **Geográfico detalhado:** provedor publica tiles ou superfícies, geometrias e pathfinding; reservado ao laboratório ou ao jogo que realmente exponha esses dados com segurança.

As três executam o mesmo pipeline de decisões institucionais. Cada regra declara a capacidade que requer; na ausência dela pode funcionar de forma abstrata, desativar-se explicitamente ou falhar de maneira controlada. **Nunca substituir silenciosamente dados desconhecidos por zero, infinito ou disponibilidade irrestrita.**

## 9. Configuração de requisitos por subsistema

```yaml
subsystems:
  leadership: {requires: [people, organizations, offices]}
  wage_payment: {requires: [balances, obligations]}
  migration: {requires: [locations, connectivity], fallback: disable}
  gathering: {requires: [extraction_sources], fallback: disable}
  police_patrol: {requires: [operational_capacity], location_optional: true}
```

O campo `requires` é um contrato proposto. O loader faz uma pré-validação e emite uma lista explícita de módulos habilitados, degradados e desabilitados antes do primeiro tick.

## 10. Critérios de aceitação da separação

- Rodar um cenário com três organizações, 15 pessoas e **nenhuma célula espacial** até o tick 1.000.
- Reproduzir o mesmo cenário de governança com um mapa sintético sem alterar as decisões não espaciais, mantidas todas as entradas iguais.
- Criar um adaptador fictício que só informe cidades e conexões; nenhuma regra essencial pode tentar ler um tile.
- Ao solicitar uma capacidade inexistente, receber resultado tipado `Unavailable`/`Unsupported`, jamais coordenadas ou recursos fabricados.
- Abrir/fechar o mapa web não modifica o hash do estado canônico.

## 11. Consequências e riscos

A abstração exige mais cuidado na identificação de quem detém a verdade, no catálogo de capacidades e no modelo de recursos. Esse custo é intencional. Evita o custo muito maior de reescrever a simulação quando um jogo não oferece API de terreno. O principal risco é abstrair excessivamente: **só criar interfaces exigidas por dois casos concretos**, começando pelo laboratório e por um adaptador de prova simplificado.
