-- Organizer MCP (docs/orchestration-plan.md): a per-agent opt-in, off for every existing agent,
-- and which agent started an agent through it. Deleting the creator keeps its agents.
ALTER TABLE agents ADD COLUMN organizer_mcp_enabled INTEGER NOT NULL DEFAULT 0;
ALTER TABLE agents ADD COLUMN created_by_agent_id TEXT REFERENCES agents (id) ON DELETE SET NULL;
