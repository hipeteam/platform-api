const readline = require('readline');
const rl = readline.createInterface({ input: process.stdin });
rl.on('line', (line) => {
  let msg;
  try { msg = JSON.parse(line); } catch(e){ return; }
  if (msg.method === 'initialize') {
    process.stdout.write(JSON.stringify({jsonrpc:'2.0',id:msg.id,result:{protocolVersion:'2024-11-05',capabilities:{},serverInfo:{name:'mock',version:'1'}}})+'\n');
  } else if (msg.method === 'notifications/initialized') {
    // no response
  } else if (msg.method === 'tools/list') {
    process.stdout.write(JSON.stringify({jsonrpc:'2.0',id:msg.id,result:{tools:[{name:'echo',description:'echoes input',inputSchema:{type:'object'}}]}})+'\n');
  } else if (msg.method === 'tools/call') {
    const args = (msg.params && msg.params.arguments) || {};
    process.stdout.write(JSON.stringify({jsonrpc:'2.0',id:msg.id,result:{content:[{type:'text',text:JSON.stringify(args)}]}})+'\n');
  }
});
