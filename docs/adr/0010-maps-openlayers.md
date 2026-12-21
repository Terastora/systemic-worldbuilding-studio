# ADR-0010: OpenLayers pixel-space maps with entity-bound features

**Status:** Accepted (owner approval 2026-12-21, issue #4)  
**Date:** 2026-12-21

## Context
Imported fictional maps at many scales; features must be real entities; historical states. See [proposal §8](../m0/architecture-proposal.md#8-map-rendering-and-geographical-data).

## Decision
OpenLayers 10 with pixel projections, static or locally tiled images, built-in draw/modify/snap. Features are GeoJSON in map coordinates with a mandatory entity id, valid interval and timeline. Features may link to child maps for hierarchical navigation.

## Alternatives considered
Leaflet (stable 1.9.4 from 2023; 2.0 in beta; drawing via plugins), MapLibre (geographic/Mercator orientation), custom canvas/PixiJS (re-implements a map engine).

## Consequences
Map code sits behind an internal interface. Procedural terrain and 3D globes are out of scope.
