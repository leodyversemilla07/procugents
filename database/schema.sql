DO $$ BEGIN
CREATE TYPE public.analysisstatus AS ENUM (
    'pending',
    'legal_check',
    'price_check',
    'scraping',
    'alerting',
    'completed',
    'error'
);
EXCEPTION WHEN duplicate_object THEN NULL; END $$;
CREATE TABLE IF NOT EXISTS public.agencies (
    id serial PRIMARY KEY,
    name character varying(200) NOT NULL,
    acronym character varying(20),
    uacs_code character varying(50),
    region character varying(50),
    category character varying(50),
    created_at timestamp without time zone
);

CREATE TABLE IF NOT EXISTS public.alerts (
    id serial PRIMARY KEY,
    title character varying(200) NOT NULL,
    description text,
    level character varying(20),
    severity character varying(20),
    contract_id character varying(100),
    status character varying(20),
    resolution_notes text,
    created_at timestamp without time zone,
    resolved_at timestamp without time zone,
    false_positive integer,
    fp_category character varying(50)
);

CREATE TABLE IF NOT EXISTS public.procurement_analysis (
    id serial PRIMARY KEY,
    contract_id character varying(100) NOT NULL,
    contract_description text NOT NULL,
    contract_amount double precision NOT NULL,
    agency character varying(200),
    source character varying(50),
    svp_category character varying(50),
    status public.analysisstatus,
    legal_findings jsonb,
    price_findings jsonb,
    scraping_results jsonb,
    llm_analysis jsonb,
    anomalies jsonb,
    alerts_created jsonb,
    error text,
    bid_findings jsonb,
    bid_flags jsonb,
    bid_risk_score integer,
    doc_findings jsonb,
    doc_flags jsonb,
    doc_risk_score integer,
    final_risk_score integer,
    all_flags jsonb,
    all_citations jsonb,
    alert_triggered integer,
    alert_report text,
    created_at timestamp without time zone,
    updated_at timestamp without time zone
);




CREATE INDEX IF NOT EXISTS ix_alerts_contract_id ON public.alerts USING btree (contract_id);
CREATE INDEX IF NOT EXISTS ix_alerts_false_positive ON public.alerts USING btree (false_positive);
CREATE INDEX IF NOT EXISTS ix_procurement_analysis_contract_id ON public.procurement_analysis USING btree (contract_id);
CREATE UNIQUE INDEX IF NOT EXISTS ix_agencies_name ON public.agencies USING btree (name);
