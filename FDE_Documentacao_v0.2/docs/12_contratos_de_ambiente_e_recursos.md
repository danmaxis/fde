# FDE-12 — Ambiente opcional, ontologia de recursos e proveniência

> **Classificação:** extensão contratual do FDE, não subsistema obrigatório. **Relacionados:** [FDE-05](05_recursos_economia_logistica_influencia.md), [FDE-11](11_fronteiras_fde_laboratorio_adaptadores.md), [FDE-13](13_estrategias_de_integracao_cartografica.md) e [FDE-14](14_protocolo_adapter_sincronizacao.md).

## 1. O problema real

Uma paisagem não determina, por si só, a economia de um jogo. Um rio pode ser (a) obstáculo visual, (b) fonte de água para uma máquina, (c) via navegável, (d) fonte de pesca, (e) recurso extraível ou (f) apenas cenário. Em Fallout 4, há indicadores de água dos assentamentos derivados de bombas/purificadores, e purificadores podem exigir água para instalação; **não é necessário nem correto concluir que todo rio é um estoque de água consumível pelo FDE**. Em RimWorld, mapas possuem células e terreno, mas o jogo básico trabalha com necessidades específicas como comida e descanso; terreno aquático não se torna automaticamente uma barra de sede. Em Kingdom Come: Deliverance, existe água como item/bebida, mas não se deve presumir uma API de captação dinâmica de todo curso d'água. Ver [fontes técnicas](16_fontes_riscos_licenciamento.md).

O FDE precisa de uma linguagem econômica comum sem impor uma interpretação universal da geografia. Para isso, distinguimos **observação física**, **oportunidade**, **serviço**, **estoque** e **direito de acesso**.

## 2. Tipos separados

| Tipo | Pergunta respondida | Exemplo | Pode existir sem mapa? |
|---|---|---|---|
| `Feature` | O que há no lugar? | Rio, mata, instalação, ponte | Sim, como atributo declarado |
| `Opportunity` | O que *poderia* ser obtido? | Potencial de pesca, fertilidade | Sim |
| `ExtractionSource` | O que *pode ser produzido* sob condições? | Serraria, purificador | Sim |
| `Stock` | Quem detém quantas unidades disponíveis? | Água tratada, combustível, créditos | Sim |
| `Service` | Qual capacidade é ofertada? | Distribuir água, transportar, proteger | Sim |
| `AccessPolicy` | Quem está autorizado ou apto? | Contrato, jurisdição, bloqueio, custo | Sim |
| `Flow` | O que foi efetivamente transferido? | Entrega de 10 unidades ao quartel | Sim |

**Invariante fundamental:** um `Feature(river)` não deve gerar unidades `Stock(potable_water)` sem uma regra explícita envolvendo infraestrutura, tecnologia, acesso e produção.

## 3. Um catálogo de recursos extensível

O Core fornece o mecanismo de quantidades, transações e receitas; o cenário ou adaptador define os tipos. Exemplos:

```yaml
resource_catalog:
  - id: credits
    kind: fungible
    unit: credit
    owner_scope: individual_or_organization
  - id: provisions
    kind: stock
    unit: ration
    portable: true
  - id: treated_water
    kind: stock
    unit: liter_equivalent
  - id: policing
    kind: service
    unit: patrol_capacity_per_day
  - id: public_trust
    kind: attribute
    unit: score_0_100
    transferable: false
```

`public_trust` não é estocável nem vendável: usa regras de percepção. O motor não permite criar uma transação de estoque desse tipo. `policing` é capacidade de serviço, não inventário de 'patrulhas'. O catálogo valida dimensões e conversões; valores financeiros podem usar inteiros escalados e quantidades fracionárias podem usar fixed point.

## 4. Provedor de ambiente: superfície pequena

Em vez de um objeto `WorldMap` universal, disponibilizar **consultas opcionais por capacidade**. Exemplo de pseudocódigo em Rust (interfaces sujeitas a revisão):

```rust
pub enum Availability<T> {
    Known { value: T, observed_at: u64, source: SourceId },
    Unknown,
    Unsupported,
    TemporarilyUnavailable,
}

pub trait LocationProvider {
    fn location_of(&self, actor: EntityId) -> Availability<LocationId>;
    fn travel_cost(&self, from: LocationId, to: LocationId)
        -> Availability<TravelCost>;
}

pub trait ResourceOpportunityProvider {
    fn opportunities_at(&self, location: LocationId)
        -> Availability<Vec<Opportunity>>;
}

pub trait FacilityProvider {
    fn productive_facilities(&self, location: LocationId)
        -> Availability<Vec<FacilityReport>>;
}
```

O desenho real deve preferir snapshots imutáveis de observações, para não fazer chamadas ao jogo durante a avaliação de decisões. Um adaptador **não é obrigado** a implementar todos os traits. Informação desconhecida é diferente de inexistência: `Unknown` não significa 'não há água'.

## 5. Proveniência, validade e confiança

Toda observação importada do jogo deve registrar `source_game`, `source_id`, `observed_at`, `expires_at` ou TTL, `scope`, `confidence` e `schema_version`. Exemplo:

```json
{
  "schema_version": 1,
  "observation_id": "fo4-workshop-water-0004",
  "kind": "service_capacity",
  "subject": "settlement:sanctuary",
  "capability": "supply_treated_water",
  "quantity": 30,
  "unit": "abstract_service_units_per_day",
  "observed_tick": 400,
  "valid_until_tick": 424,
  "authority": "game",
  "provenance": "adapter:workshop_rating"
}
```

O valor `30` é **ilustrativo e hipotético**, não um valor real de Sanctuary. O campo é abstração de serviço; se o jogo não revelar estoque de água potável, não criar estoque físico correspondente. A conversão deve ser declarada no perfil do adaptador e sujeita a testes.

## 6. Catálogo de capacidades, não de terrenos

O laboratório tem `terrain_river`, `terrain_forest`, `terrain_farm` e extratores. Um adaptador de Fallout 4 talvez ofereça `settlement_water_rating` e `settlement_food_rating`. RimWorld pode fornecer produção agrícola, estoques de comida e rotas para caravanas. Kingdom Come pode oferecer inventários, mercados e localidades, conforme suas APIs demonstráveis. **Todos podem gerar `SupplyCapacity` compatíveis, sem compartilhar a mesma geometria.**

| Pergunta do motor | Laboratório | Fallout 4 (exemplo de mapeamento) | RimWorld (exemplo de mapeamento) |
|---|---|---|---|
| Quantos alimentos a facção pode fornecer? | Fazendas + trabalhadores e estoques | Indicadores de assentamento ou inventários suportados | Inventários e produção observável |
| Há rota entre A e B? | Grafo de estradas sintético | Conexão semântica entre locais definidos | Caminhos/caravanas quando expostos |
| Existe rio neste tile? | Sim | `Unsupported` salvo API confirmada | Opcional, se exportar terreno |
| Um cidadão pode comprar comida? | Mercado simulado | Comércio/serviço mapeado, se disponível | Trabalho e comércio mapeados |

São **estratégias propostas**, não afirmações de que os jogos expõem as mesmas APIs nem implementações realizadas.

## 7. Modelos de produção

### 7.1. Modelo de produção por contrato

A facção recebe oferta de `provisions=10/day` independentemente de relevo: útil para jogos sem economia territorial exposta. A entrega ainda exige pagamento, contrato válido e acesso.

### 7.2. Modelo por instalação

A instalação observada fornece produção sob condições. Exemplo: `purifier_production = min(capacity, available_power, required_inputs)`; evento de dano reduz sua capacidade. O provedor é autoridade quanto à disponibilidade física; o FDE pode administrar **somente o componente econômico adicional sob sua responsabilidade**.

### 7.3. Modelo por terreno explorável

Usado no laboratório. O potencial por tile é transformado por trabalhadores, ferramentas e regeneração. Este modelo **não é obrigatório** para nenhum mod.

## 8. Quem calcula a produção e evita dupla contagem?

Definir `production_authority: game | fde` por fluxo. Quando o jogo calcula produção de água do assentamento, o FDE lê capacidade observada e decide consequências políticas, **sem creditar simultaneamente água produzida por seu próprio sistema**. Se houver um `synthetic_fde_stock` usado apenas na economia do mod, sua conversão para itens nativos deve ocorrer em pontos bem definidos, com comando confirmado.

Exemplo de configuração:

```yaml
flow_binding:
  native_metric: workshop_water_rating
  fde_service: supply_treated_water
  authority: game
  import_mode: capacity_snapshot
  export_mode: none
  refresh_interval_ticks: 24
  fallback_when_missing: unknown_disable_dependent_rules
```

Não é apropriado exportar `+20 water` como item se a origem era apenas uma *rating* de produção: grandezas diferentes precisam de conversão explícita.

## 9. Ausência e degradação controlada

- Sem `ResourceOpportunityProvider`: extração ambiental fica desabilitada, mas comércio e salários continuam.
- Sem `LocationProvider`: NPCs mantêm relações/necessidades abstratas; logística pode usar custos padrão **somente se explicitamente configurados pelo cenário**.
- Sem acesso aos inventários nativos: economia trabalha com orçamento abstrato ou indicadores, identificados claramente como tais.
- Sem atualização por longo período: observações tornam-se `stale`; regras sensíveis pausam e registram motivo.

## 10. Testes necessários

1. `river=true` e ausência de instalação não geram água por tick.
2. Capacidade de água de assentamento pode mudar por observação sem gerar itens nativos.
3. `Unknown`, `Unsupported`, `0` e `Known(value>0)` produzem comportamentos distintos.
4. Origem `game` não recebe produção duplicada do FDE.
5. A mesma sequência de observações ordenadas reproduz o mesmo histórico econômico.
6. Regras institucionais funcionam mesmo sem `LocationProvider` e sem `ResourceOpportunityProvider`.

## 11. Gatilhos para ampliar a abstração

Somente incorporar rios, biomas, clima, altitude ou tiles ao contrato quando um caso funcional exigir e pelo menos um adaptador ou o laboratório fornecer dados verificáveis. A abstração deve evoluir por **necessidades comprovadas**, nunca por imaginar todas as propriedades de todos os jogos de antemão.
