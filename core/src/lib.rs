//! SPROBA core (Волна 1, Н1.1 «Каркас»).
//! Адаптер вызывает движок чистой комнаты как внешний процесс (MCP stdio, JSON-RPC),
//! модель проекта задаёт офлайн-структуру папок, фикстуры делают контракт проверяемым.
pub mod adapter;
pub mod fixtures;
pub mod pins;
pub mod project;
