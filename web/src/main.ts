import { mount } from 'svelte'
// Copied unchanged from subtexture-ui d660c2e (web/src/shared/base.css); change it there first.
import './shared/base.css'
import App from './App.svelte'

export default mount(App, { target: document.getElementById('app')! })
