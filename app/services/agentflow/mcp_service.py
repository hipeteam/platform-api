from typing import List, Optional
from uuid import UUID
from sqlalchemy.orm import Session
from fastapi import HTTPException

from app.models.agentflow import AgentFlowMCPServer
from app.schemas.agentflow import (
    AgentFlowMCPServerCreate, AgentFlowMCPServerUpdate, AgentFlowMCPServerResponse,
)


class MCPService:
    def create_mcp_server(self, db: Session, payload: AgentFlowMCPServerCreate) -> AgentFlowMCPServer:
        server = AgentFlowMCPServer(
            name=payload.name,
            transport=payload.transport,
            config_json=payload.config,
            enabled=payload.enabled,
            allowed_tools_json=payload.allowed_tools,
        )
        db.add(server)
        db.commit()
        db.refresh(server)
        return server

    def get_mcp_server(self, db: Session, server_id: UUID) -> AgentFlowMCPServer:
        server = db.query(AgentFlowMCPServer).filter(AgentFlowMCPServer.id == server_id).first()
        if not server:
            raise HTTPException(status_code=404, detail="MCP Server not found")
        return server

    def list_mcp_servers(self, db: Session) -> List[AgentFlowMCPServer]:
        return db.query(AgentFlowMCPServer).all()

    def update_mcp_server(
        self, db: Session, server_id: UUID, payload: AgentFlowMCPServerUpdate
    ) -> AgentFlowMCPServer:
        server = self.get_mcp_server(db, server_id)
        for field, value in payload.model_dump(exclude_unset=True).items():
            if field == "config":
                server.config_json = value
            elif field == "allowed_tools":
                server.allowed_tools_json = value
            else:
                setattr(server, field, value)
        db.commit()
        db.refresh(server)
        return server

    def delete_mcp_server(self, db: Session, server_id: UUID) -> None:
        server = self.get_mcp_server(db, server_id)
        db.delete(server)
        db.commit()


mcp_service = MCPService()