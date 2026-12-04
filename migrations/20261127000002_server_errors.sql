-- Server errors (5xx, panics included) counted per day, route template and status. No user, no
-- path, no message: enough to notice that something is failing, with the detail left in the logs.
CREATE TABLE server_errors (
    day TEXT NOT NULL,
    route TEXT NOT NULL,
    status INTEGER NOT NULL,
    count INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (day, route, status)
);
