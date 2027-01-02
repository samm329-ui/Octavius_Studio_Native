import json
from pathlib import Path
import tempfile
import unittest
from analyze_media_pipeline_trace import summarize


class PipelineTraceTests(unittest.TestCase):
    def test_correlates_worker_and_preview_without_claiming_causation(self):
        with tempfile.TemporaryDirectory() as tmp:
            root=Path(tmp)
            app=root/'app.log'
            app.write_text('',encoding='utf-8')
            events=root/'pipeline-1.jsonl'
            def event(name,t,fields):
                return {'pipeline_trace':1,'event':name,'qpc_us':t,'fields':fields}
            ident={'id':1,'generation':2}
            window={'clip':'c','window':0,'revision':1,'seek_serial':1,'generation':3}
            events.write_text(''.join(json.dumps(r)+'\n' for r in [
                event('audio_request_submit',1000,ident),event('worker_accept',1100,ident),
                event('decode_start',1200,ident),event('decode_end',2200,{**ident,'ok':True}),
                event('audio_window_published',2400,window),event('audio_window_adopted',2600,window)
            ]),encoding='utf-8')
            preview=root/'preview.jsonl'
            preview.write_text(''.join(json.dumps({'event':n,'qpc_us':t,'fields':f})+'\n' for n,t,f in [
                ('render_scheduled',1000,{'generation':3,'revision':1,'frame_index':0}),
                ('render_live_underrun',1500,{'count':2}),
                ('live_render',2500,{'generation':3,'revision':1,'frame_index':0,'scene_timing':{}})
            ]),encoding='utf-8')
            result=summarize(app,[preview],[events])
            self.assertEqual(result['underrun_frames_during_decode'],2)
            self.assertEqual(result['request_latency']['decode']['p50_ms'],1)
            self.assertEqual(result['request_latency']['window_publish_to_adoption']['p50_ms'],0.2)
            self.assertEqual(result['render_scheduled_to_return_observed']['count'],1)
            self.assertTrue(result['burst_context'][0]['decode_active_at_start'])


if __name__=='__main__':
    unittest.main()
