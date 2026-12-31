PRAGMA foreign_keys = ON;

-- Achado 5: unicidade de nome/identidade normalizada também no banco,
-- não só no check-then-insert da aplicação (corrida virava duplicata).
-- lower()/trim() do SQLite cobrem ASCII e espaços; a aplicação continua
-- conferindo com lowercase Unicode antes de gravar.
CREATE UNIQUE INDEX IF NOT EXISTS ux_meliponaries_name_key
    ON meliponaries (lower(trim(name)));

CREATE UNIQUE INDEX IF NOT EXISTS ux_species_identity_key
    ON species (CASE
        WHEN scientific_name IS NOT NULL AND trim(scientific_name) <> ''
            THEN 'scientific:' || lower(trim(scientific_name))
        ELSE 'common:' || lower(trim(common_name))
             || '|genus:' || lower(trim(coalesce(genus, '')))
    END);

-- Achado 11: documento anulado não bloqueia recadastro da mesma referência.
DROP INDEX IF EXISTS ux_movement_document_reference;
CREATE UNIQUE INDEX IF NOT EXISTS ux_movement_document_reference
    ON movement_documents (movement_id, document_type, reference_number)
    WHERE voided_at IS NULL;

-- Achado 8: relógio único local. Os DEFAULT CURRENT_TIMESTAMP das
-- migrations antigas são UTC e não podem ser alterados sem reconstruir
-- cada tabela; estes triggers normalizam created_at/updated_at para a
-- hora local somente quando o valor veio do default (igual ao
-- CURRENT_TIMESTAMP do instante da inserção). Valor explícito
-- histórico é preservado.
CREATE TRIGGER IF NOT EXISTS trg_local_clock_meliponaries AFTER INSERT ON meliponaries
WHEN NEW.created_at = CURRENT_TIMESTAMP OR NEW.updated_at = CURRENT_TIMESTAMP
BEGIN
    UPDATE meliponaries SET
        created_at = CASE WHEN NEW.created_at = CURRENT_TIMESTAMP
            THEN datetime('now', 'localtime') ELSE NEW.created_at END,
        updated_at = CASE WHEN NEW.updated_at = CURRENT_TIMESTAMP
            THEN datetime('now', 'localtime') ELSE NEW.updated_at END
    WHERE id = NEW.id;
END;

CREATE TRIGGER IF NOT EXISTS trg_local_clock_species AFTER INSERT ON species
WHEN NEW.created_at = CURRENT_TIMESTAMP OR NEW.updated_at = CURRENT_TIMESTAMP
BEGIN
    UPDATE species SET
        created_at = CASE WHEN NEW.created_at = CURRENT_TIMESTAMP
            THEN datetime('now', 'localtime') ELSE NEW.created_at END,
        updated_at = CASE WHEN NEW.updated_at = CURRENT_TIMESTAMP
            THEN datetime('now', 'localtime') ELSE NEW.updated_at END
    WHERE id = NEW.id;
END;

CREATE TRIGGER IF NOT EXISTS trg_local_clock_boxes AFTER INSERT ON boxes
WHEN NEW.created_at = CURRENT_TIMESTAMP OR NEW.updated_at = CURRENT_TIMESTAMP
BEGIN
    UPDATE boxes SET
        created_at = CASE WHEN NEW.created_at = CURRENT_TIMESTAMP
            THEN datetime('now', 'localtime') ELSE NEW.created_at END,
        updated_at = CASE WHEN NEW.updated_at = CURRENT_TIMESTAMP
            THEN datetime('now', 'localtime') ELSE NEW.updated_at END
    WHERE id = NEW.id;
END;

CREATE TRIGGER IF NOT EXISTS trg_local_clock_colonies AFTER INSERT ON colonies
WHEN NEW.created_at = CURRENT_TIMESTAMP OR NEW.updated_at = CURRENT_TIMESTAMP
BEGIN
    UPDATE colonies SET
        created_at = CASE WHEN NEW.created_at = CURRENT_TIMESTAMP
            THEN datetime('now', 'localtime') ELSE NEW.created_at END,
        updated_at = CASE WHEN NEW.updated_at = CURRENT_TIMESTAMP
            THEN datetime('now', 'localtime') ELSE NEW.updated_at END
    WHERE id = NEW.id;
END;

CREATE TRIGGER IF NOT EXISTS trg_local_clock_app_metadata AFTER INSERT ON app_metadata
WHEN NEW.updated_at = CURRENT_TIMESTAMP
BEGIN
    UPDATE app_metadata SET updated_at = datetime('now', 'localtime')
    WHERE key = NEW.key;
END;

CREATE TRIGGER IF NOT EXISTS trg_local_clock_occupancies AFTER INSERT ON colony_box_occupancies
WHEN NEW.created_at = CURRENT_TIMESTAMP
BEGIN
    UPDATE colony_box_occupancies SET created_at = datetime('now', 'localtime')
    WHERE id = NEW.id;
END;

CREATE TRIGGER IF NOT EXISTS trg_local_clock_inspections AFTER INSERT ON inspections
WHEN NEW.created_at = CURRENT_TIMESTAMP
BEGIN
    UPDATE inspections SET created_at = datetime('now', 'localtime')
    WHERE id = NEW.id;
END;

CREATE TRIGGER IF NOT EXISTS trg_local_clock_events AFTER INSERT ON colony_events
WHEN NEW.created_at = CURRENT_TIMESTAMP
BEGIN
    UPDATE colony_events SET created_at = datetime('now', 'localtime')
    WHERE id = NEW.id;
END;

CREATE TRIGGER IF NOT EXISTS trg_local_clock_divisions AFTER INSERT ON colony_divisions
WHEN NEW.created_at = CURRENT_TIMESTAMP
BEGIN
    UPDATE colony_divisions SET created_at = datetime('now', 'localtime')
    WHERE id = NEW.id;
END;

CREATE TRIGGER IF NOT EXISTS trg_local_clock_feedings AFTER INSERT ON feedings
WHEN NEW.created_at = CURRENT_TIMESTAMP
BEGIN
    UPDATE feedings SET created_at = datetime('now', 'localtime')
    WHERE id = NEW.id;
END;

CREATE TRIGGER IF NOT EXISTS trg_local_clock_production AFTER INSERT ON production_records
WHEN NEW.created_at = CURRENT_TIMESTAMP
BEGIN
    UPDATE production_records SET created_at = datetime('now', 'localtime')
    WHERE id = NEW.id;
END;

CREATE TRIGGER IF NOT EXISTS trg_local_clock_movements AFTER INSERT ON colony_movements
WHEN NEW.created_at = CURRENT_TIMESTAMP
BEGIN
    UPDATE colony_movements SET created_at = datetime('now', 'localtime')
    WHERE id = NEW.id;
END;

CREATE TRIGGER IF NOT EXISTS trg_local_clock_maintenance AFTER INSERT ON box_maintenance_records
WHEN NEW.created_at = CURRENT_TIMESTAMP
BEGIN
    UPDATE box_maintenance_records SET created_at = datetime('now', 'localtime')
    WHERE id = NEW.id;
END;

CREATE TRIGGER IF NOT EXISTS trg_local_clock_lifecycle AFTER INSERT ON colony_lifecycle_records
WHEN NEW.created_at = CURRENT_TIMESTAMP
BEGIN
    UPDATE colony_lifecycle_records SET created_at = datetime('now', 'localtime')
    WHERE id = NEW.id;
END;

CREATE TRIGGER IF NOT EXISTS trg_local_clock_documents AFTER INSERT ON movement_documents
WHEN NEW.created_at = CURRENT_TIMESTAMP
BEGIN
    UPDATE movement_documents SET created_at = datetime('now', 'localtime')
    WHERE id = NEW.id;
END;

CREATE TRIGGER IF NOT EXISTS trg_local_clock_photos AFTER INSERT ON inspection_photos
WHEN NEW.created_at = CURRENT_TIMESTAMP
BEGIN
    UPDATE inspection_photos SET created_at = datetime('now', 'localtime')
    WHERE id = NEW.id;
END;

CREATE TRIGGER IF NOT EXISTS trg_local_clock_box_state AFTER INSERT ON box_state_records
WHEN NEW.created_at = CURRENT_TIMESTAMP
BEGIN
    UPDATE box_state_records SET created_at = datetime('now', 'localtime')
    WHERE id = NEW.id;
END;

CREATE TRIGGER IF NOT EXISTS trg_local_clock_audit AFTER INSERT ON audit_records
WHEN NEW.created_at = CURRENT_TIMESTAMP
BEGIN
    UPDATE audit_records SET created_at = datetime('now', 'localtime')
    WHERE id = NEW.id;
END;

CREATE TRIGGER IF NOT EXISTS trg_local_clock_transport AFTER INSERT ON transport_returns
WHEN NEW.created_at = CURRENT_TIMESTAMP
BEGIN
    UPDATE transport_returns SET created_at = datetime('now', 'localtime')
    WHERE id = NEW.id;
END;

CREATE TRIGGER IF NOT EXISTS trg_local_clock_attachments AFTER INSERT ON managed_attachments
WHEN NEW.created_at = CURRENT_TIMESTAMP
BEGIN
    UPDATE managed_attachments SET created_at = datetime('now', 'localtime')
    WHERE id = NEW.id;
END;

-- O trigger de fechamento de ocupação (0010) gravava ended_at em UTC.
DROP TRIGGER IF EXISTS trg_terminal_colony_closes_active_box;
CREATE TRIGGER IF NOT EXISTS trg_terminal_colony_closes_active_box
AFTER UPDATE OF status ON colonies
FOR EACH ROW
WHEN NEW.status IN ('lost', 'inactive', 'transferred')
 AND OLD.status <> NEW.status
BEGIN
    UPDATE colony_box_occupancies
    SET ended_at = datetime('now', 'localtime')
    WHERE colony_id = NEW.id AND ended_at IS NULL;
END;
