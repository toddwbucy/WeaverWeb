-- **Whether each line of a run follows the one before it** (Spec 7.13), or a
-- break that was kept says why not. The reader of old traces finds it out from
-- the run's file. None means that nobody looked, which matters only where
-- breaks of the run were counted together and not kept each by itself.
ALTER TABLE trace.run ADD COLUMN follows BOOLEAN;
