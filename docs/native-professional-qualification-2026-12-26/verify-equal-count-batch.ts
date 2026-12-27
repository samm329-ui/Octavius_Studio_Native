import assert from 'node:assert/strict';
import { EngineStore } from '../../apps/editor-ui/src/features/editor/engine/engine-core/store';
import { createEmptyProject } from '../../apps/editor-ui/src/features/editor/engine/engine-core/factories';

function fixture() {
  const project = createEmptyProject();
  const track = Object.values(project.tracks).find(t => t.type === 'audio')!;
  const clip = (id: string) => ({ id, type: 'audio', trackId: track.id, name: id,
    display: { from: 0, to: 400 }, trim: { from: 0, to: 400 }, appliedEffects: [] });
  const store = new EngineStore(project);
  const add = (id: string) => store.dispatch({ type: 'ADD_CLIP', payload: { clip: clip(id), trackId: track.id } } as any, { skipHistory: true });
  const remove = (id: string) => store.dispatch({ type: 'DELETE_CLIP', payload: { clipIds: [id] } } as any, { skipHistory: true });
  add('old');
  return { store, add, remove };
}

for (const order of ['add-first', 'delete-first']) {
  const { store, add, remove } = fixture();
  store.beginBatch();
  if (order === 'add-first') { add('new'); remove('old'); }
  else { remove('old'); add('new'); }
  assert.deepEqual(Object.keys(store.getState().clips), ['new']);
  assert.throws(() => store.endBatch('replace'), /appliedEffects/);
  console.log(order, 'local replacement applied, endBatch throws on missing before/after clip');
}

{
  const { store, add } = fixture();
  store.beginBatch(); add('new');
  assert.doesNotThrow(() => store.endBatch('add'));
  console.log('different count control: endBatch succeeds');
}
